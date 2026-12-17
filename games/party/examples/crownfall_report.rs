//! The Crownfall measurement harness, on the public bout interface.
//!
//! ```text
//! crownfall_report pacing [seats=8] [samples=48] [threads=6] [rush|duel|yule]
//! crownfall_report duel [items]
//! crownfall_report tower
//! crownfall_report survival
//! crownfall_report progression
//! crownfall_report casts
//! crownfall_report noise [seats=8] [samples=400] [threads=6] [sets=5] [rush|duel]
//! crownfall_report fight <champion> <level> [two] <champion> <level> [two]
//! crownfall_report burst [seconds=4] [champion]
//! crownfall_report shield
//! crownfall_report versus <champion> [runs=50]
//! crownfall_report timeline [sample=0] [seats=8] [rush|duel]
//! crownfall_report walks
//! crownfall_report lanes [seats=8] [samples=48] [threads=6] [rush]
//! ```
//!
//! `pacing` plays bot matches with spread seeds and prints match length,
//! timeouts, the first knock-out, deaths to towers, level times, tower kill
//! times, the win rate by gold lead at 8:00 and the economy tables. Seeds barely change a bot
//! match, so identical matches are counted once and the count of distinct
//! matches is printed beside every figure.
//!
//! `duel` plays every champion against a copy of itself at levels 1, 6, 11
//! and 16 with both sides using everything and nobody running, and prints
//! the seconds to a knock-out with and without ultimates. `items` gives each
//! champion its recommended build for the level, with a last column for
//! level 16 with no Defence item. `pacing` also prints gold, levels and
//! finished items by seat and minute.
//!
//! `burst` stands each champion still in front of each Assassin, or of the
//! champion named by index, and prints the share of its health it loses to a
//! landed combo. `versus` is one
//! champion's row of the round robin, opponent by opponent.
//!
//! `shield` stands a Carry with each support, or none, beside it, focused
//! by an Assassin and a Caster, and prints how long the Carry stands and
//! how much shield it was given.
//!
//! `tower` stands each champion alone under an enemy outer tower at level 1.
//!
//! `timeline` plays one match of the pacing run and prints what happened
//! when: towers, the Rift, camps, knock-outs and the Crowns each minute.
//!
//! `lanes` plays bot matches and prints the lane pets: how many a wave
//! brings of each kind, how many stand in a lane at once, how far apart
//! they stand marching and fighting, and the gold and experience they pay.
//!
//! `walks` prints the Clash map's size and the walking time between its key
//! points at a plain 4.8 Move Speed, along the routes orders walk.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use party::bout::{Bout, Contestant, Input};
use party::pet_arena::{
    ARENA_RADIUS, BOARD_WALLS, BRUSH, BUFF_CAMPS, CHAMPIONS, CROWN_FOOTPRINT, CROWN_POS, Class,
    CrownfallPaths, DuelSetup, HUT_POS, ITEMS, ItemTier, JUNGLE_WALLS, LANE_Z, MatchReport, PORTALS,
    LanePet, PetArena, PetKind, RIFT_RADIUS, SNOWLING_CAMPS, StagedFighter, TOWER_FOOTPRINT, TRAIL_BOOTS, Tuning,
    base_stats, class_of, clash_tower_sites, lane_path_z, mitigation, recommended_build,
};

const TICK: f32 = 1.0 / 60.0;
/// `duel` on the command line plays Crownfall Duel wherever `rush` would play Rush.
static DUEL: AtomicBool = AtomicBool::new(false);
fn duel_format() -> bool { DUEL.load(Ordering::Relaxed) }
/// `yule` on the command line plays Crownfall Yuletide wherever Clash would play.
static YULE: AtomicBool = AtomicBool::new(false);
fn yule_format() -> bool { YULE.load(Ordering::Relaxed) }

/// `CROWNFALL_SEED_SET=3` plays another set of matches under the same rules: set 0 is the one
/// every earlier table was measured on.
fn seed_set() -> u64 {
    std::env::var("CROWNFALL_SEED_SET").ok().and_then(|set| set.parse().ok()).unwrap_or(0)
}
/// The seeds of one set of samples; sets never share a seed.
fn seeds_of(set: u64, samples: u64) -> Vec<u64> {
    (0..samples).map(|sample| spread(sample + 1_000_000 * set)).collect()
}
fn spread(sample: u64) -> u64 {
    let mut value = sample.wrapping_add(100).wrapping_add(0x9E3779B97F4A7C15);
    value = (value ^ value >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
    value = (value ^ value >> 27).wrapping_mul(0x94D049BB133111EB);
    value ^ value >> 31
}
/// `CROWNFALL_TUNE=inner=7000,surge1=70` plays with other numbers than the
/// rules' own, to try a value without a rebuild.
fn tuning() -> Tuning {
    let mut tuning = base_tuning();
    let Ok(text) = std::env::var("CROWNFALL_TUNE") else { return tuning };
    for (name, value) in text.split(',').filter_map(|pair| pair.split_once('=')) {
        let value: f32 = value.trim().parse().expect("a number");
        match name.trim() {
            "outer" => tuning.tower_hp[0] = value,
            "inner" => tuning.tower_hp[1] = value,
            "last" => tuning.tower_hp[2] = value,
            "crown" => tuning.crown_hp = value,
            "share1" => tuning.structure_share[0] = value,
            "share2" => tuning.structure_share[1] = value,
            "share3" => tuning.structure_share[2] = value,
            "surge0" => tuning.surge_seconds[0] = value,
            "surge1" => tuning.surge_seconds[1] = value,
            "surge2" => tuning.surge_seconds[2] = value,
            "surge_pet" => tuning.surge_pet = value,
            "champion_structure" => tuning.champion_structure = value,
            "pet_structure" => tuning.pet_structure = value,
            "rift_first" => tuning.rift_first = value,
            "rift_return" => tuning.rift_return = value,
            "rift_trailing_pull" => tuning.rift_trailing_pull = value,
            "pack_from" => tuning.pack_from = value,
            "short_outer" => tuning.short_tower_hp[0] = value,
            "short_inner" => tuning.short_tower_hp[1] = value,
            "short_crown" => tuning.short_crown_hp = value,
            "short_overtime" => tuning.short_overtime = value,
            "short_overtime_structure" => tuning.short_overtime_structure = value,
            "short_overtime_plows" => tuning.short_overtime_plows = value > 0.0,
            "short_pet_structure" => tuning.short_pet_structure = value,
            "short_hit_cap" => tuning.short_hit_cap = value,
            "short_respawn_grows_from" => tuning.short_respawn_grows_from = value,
            "short_pack_from" => tuning.short_pack_from = value,
            "short_backdoor" => tuning.short_backdoor = value,
            "short_race_health" => tuning.short_race_health = value,
            "short_stop" => tuning.short_stop = value,
            "bots_off" => tuning.bots_off = value as u32,
            "wave" => tuning.wave_seconds = value,
            "short_wave" => tuning.short_wave_seconds = value,
            "pet_gold" => tuning.pet_gold = value,
            "pet_xp" => tuning.pet_xp = value,
            "plow_early" => tuning.plow_every[0] = value as u32,
            "plow_late" => tuning.plow_every[1] = value as u32,
            "short_plow" => tuning.short_plow_every = value as u32,
            other => panic!("unknown tuning name {other}"),
        }
    }
    tuning
}
/// `CROWNFALL_HEAD_START=500` gives every champion of one team (blue on
/// even seeds, red on odd) that much gold before the gates open.
fn head_start() -> Option<u16> {
    std::env::var("CROWNFALL_HEAD_START").ok()?.parse().ok()
}
fn base_tuning() -> Tuning {
    if duel_format() { Tuning::duel() } else { Tuning::default() }
}
fn new_match(contestants: &[Contestant], seed: u64, rush: bool) -> PetArena {
    let mut game = if duel_format() { PetArena::new_crown_duel(contestants, seed) }
        else if rush { PetArena::new_short(contestants, seed) }
        else if yule_format() { PetArena::new_yule(contestants, seed) }
        else { PetArena::new(1, contestants, seed) };
    let tuning = tuning();
    if tuning != base_tuning() { game.retune(tuning); }
    // `CROWNFALL_MIRROR=1` gives red blue's champions, seat for seat.
    if std::env::var("CROWNFALL_MIRROR").is_ok() { game.mirror_champions(); }
    if let Some(gold) = head_start() { game.head_start((seed & 1) as u8, gold); }
    // `CROWNFALL_NO_CONTESTS=1` plays Clash without the portal pads.
    if std::env::var("CROWNFALL_NO_CONTESTS").is_ok() { game.without_party_contests(); }
    game
}
/// Bot skill by team: Steady (0.7) for both, or `CROWNFALL_SKILLS=0.7,0.3`
/// for an uneven match (blue first; under 0.5 is Easy, 0.85 and up Sharp).
fn skills() -> [f32; 2] {
    let text = std::env::var("CROWNFALL_SKILLS").unwrap_or_default();
    let mut skills = text.split(',').filter_map(|skill| skill.trim().parse::<f32>().ok());
    [skills.next().unwrap_or(0.7), skills.next().unwrap_or(0.7)]
}
fn roster(seats: u8, seed: u64) -> Vec<Contestant> {
    // The stronger side alternates so the side of the map cancels out.
    let skills = skills();
    let flip = usize::from(seed & 1 == 1 && skills[0] != skills[1]);
    // `CROWNFALL_SWAP_SIDES=1` seats the even seats on red, to tell a bias
    // of the map's side from one of the order champions are kept in.
    let swap = u8::from(std::env::var("CROWNFALL_SWAP_SIDES").is_ok());
    (0..seats).map(|seat| Contestant::bot(seat, skills[(usize::from(seat % 2) + flip) % 2])
        .on_team((seat + swap) % 2)).collect()
}
fn play(seats: u8, seed: u64, rush: bool) -> MatchReport {
    let contestants = roster(seats, seed);
    let mut game = new_match(&contestants, seed, rush);
    let mut events = Vec::new();
    while game.placements().is_none() {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, TICK)))
            .collect::<Vec<_>>();
        game.step(&inputs, TICK, &mut events);
        events.clear();
    }
    game.report()
}
fn median(values: &mut [f32]) -> Option<f32> {
    if values.is_empty() { return None; }
    values.sort_by(f32::total_cmp);
    Some(values[values.len() / 2])
}
fn mean(values: &[f32]) -> Option<f32> {
    (!values.is_empty()).then(|| values.iter().sum::<f32>() / values.len() as f32)
}
fn clock(seconds: Option<f32>) -> String {
    seconds.map_or("none".to_string(), |seconds|
        format!("{}:{:02}", seconds as u32 / 60, seconds as u32 % 60))
}

/// Every match of one seed set, played on `threads` threads.
fn play_set(seats: u8, set: u64, samples: u64, threads: usize, rush: bool) -> Vec<MatchReport> {
    let seeds = seeds_of(set, samples);
    let mut reports = Vec::new();
    std::thread::scope(|scope| {
        let handles = (0..threads).map(|thread| {
            let seeds = &seeds;
            scope.spawn(move || seeds.iter().skip(thread).step_by(threads)
                .map(|seed| play(seats, *seed, rush)).collect::<Vec<_>>())
        }).collect::<Vec<_>>();
        for handle in handles { reports.extend(handle.join().unwrap()); }
    });
    reports
}
/// The same rules on several sets of matches: how far each headline figure and each seat's win
/// rate moves when nothing has changed. A difference between two runs means something only when
/// it is clearly larger than the range printed here.
fn noise(seats: u8, samples: u64, threads: usize, sets: u64, rush: bool) {
    let seat_names = ["Top", "Carry", "Support", "Roamer", "any"];
    let mut lines = Vec::new();
    let mut cells = BTreeMap::<(usize, usize), Vec<(u32, u32)>>::new();
    for set in 0..sets {
        let reports = play_set(seats, set, samples, threads, rush);
        let lengths = reports.iter().map(|report| report.seconds).collect::<Vec<_>>();
        let blue = reports.iter().filter(|report| report.winner == Some(0)).count();
        // The pacing report's own count: matches whose first Rift was taken and that had a winner.
        let firsts = reports.iter().filter_map(|report|
            Some((report.rifts.first()?.team?, report.winner?))).collect::<Vec<_>>();
        let first_rift = firsts.iter().filter(|(rift, winner)| rift == winner).count();
        let stopped = reports.iter().filter(|report| report.timed_out).count();
        lines.push(format!("  set {set}: mean length {}, blue won {blue} of {}, first Rift's winner \
            won {first_rift} of {}, at the hard stop {stopped}", clock(mean(&lengths)), reports.len(),
            firsts.len()));
        let mut tally = BTreeMap::<(usize, usize), (u32, u32)>::new();
        for report in &reports {
            for row in &report.champions {
                let cell = tally.entry((row.position.unwrap_or(4).min(4), row.champion)).or_default();
                cell.0 += 1;
                cell.1 += u32::from(report.winner == Some(row.team));
            }
        }
        for (key, cell) in tally { cells.entry(key).or_default().push(cell); }
    }
    println!("{sets} sets of {samples} matches under the same rules ({} seats{}):", seats,
        if duel_format() { ", Duel" } else if rush { ", Rush" } else { "" });
    for line in lines { println!("{line}"); }
    println!("Wins of picks by seat and champion in each set, then the lowest and highest:");
    for ((seat, champion), sets) in cells {
        let shares = sets.iter().map(|(picks, wins)| 100.0 * *wins as f32 / (*picks).max(1) as f32)
            .collect::<Vec<_>>();
        let (low, high) = shares.iter().fold((f32::MAX, f32::MIN), |(low, high), share|
            (low.min(*share), high.max(*share)));
        println!("  {:<7} {:<10} {}  range {low:.0} to {high:.0} ({:.0} points; about {} picks a set)",
            seat_names[seat], CHAMPIONS[champion], shares.iter().map(|share| format!("{share:>3.0}%"))
                .collect::<Vec<_>>().join(" "), high - low,
            sets.iter().map(|(picks, _)| *picks).sum::<u32>() / sets.len().max(1) as u32);
    }
}
fn pacing(seats: u8, samples: u64, threads: usize, rush: bool) {
    let set = seed_set();
    if set != 0 { println!("seed set {set}"); }
    let reports = play_set(seats, set, samples, threads, rush);
    // A bot match is close to deterministic given its draft: two samples
    // that end on the same tick with the same Crowns are one match.
    let mut distinct = BTreeMap::new();
    for report in &reports {
        let knock_outs = report.champions.iter().map(|c| u32::from(c.deaths)).sum::<u32>();
        let last_hits = report.champions.iter().map(|c| u32::from(c.last_hits)).sum::<u32>();
        distinct.entry(((report.seconds * 60.0).round() as i64,
            report.crown_hp.map(|hp| hp.round() as i64), knock_outs, last_hits))
            .or_insert_with(|| report.clone());
    }
    let matches = distinct.values().collect::<Vec<_>>();
    let label = if duel_format() { "Duel".to_string() } else if rush { "Rush".to_string() }
        else if yule_format() { format!("Yuletide {seats} seats") }
        else { format!("Clash {seats} seats") };
    println!("{label}: {} samples, {} distinct matches (figures below are over distinct matches)",
        reports.len(), matches.len());
    let mut lengths = matches.iter().map(|report| report.seconds).collect::<Vec<_>>();
    let timeouts = matches.iter().filter(|report| report.timed_out).count();
    let wins = [0u8, 1].map(|team| matches.iter().filter(|r| r.winner == Some(team)).count());
    println!("  length mean {} median {} shortest {} longest {}; timeouts {}; blue {} red {}",
        clock(mean(&lengths)), clock(median(&mut lengths)),
        clock(lengths.first().copied()), clock(lengths.last().copied()), timeouts,
        wins[0], wins[1]);
    let mut first = matches.iter().filter_map(|r| r.first_knock_out.map(|(at, _)| at))
        .collect::<Vec<_>>();
    let by_champion = matches.iter().filter(|r| r.first_knock_out.is_some_and(|(_, c)| c)).count();
    println!("  first knock-out median {} (earliest {}, latest {}), by a champion in {} of {}",
        clock(median(&mut first)), clock(first.first().copied()), clock(first.last().copied()),
        by_champion, first.len());
    let champions = matches.iter().map(|r| r.champions.len()).sum::<usize>().max(1);
    let tower_deaths = matches.iter().map(|r| r.tower_deaths).sum::<u32>();
    let deaths = matches.iter().flat_map(|r| &r.champions).map(|c| u32::from(c.deaths)).sum::<u32>();
    println!("  deaths to towers {:.2} a match, {:.3} a champion; knock-outs {:.1} a match",
        tower_deaths as f32 / matches.len() as f32, tower_deaths as f32 / champions as f32,
        deaths as f32 / matches.len() as f32);
    for (name, position) in [("solo laner", Some(0)), ("carry", Some(1)), ("support", Some(2)),
        ("roamer", Some(3)), ("any seat", None)] {
        let times = (0..3).map(|gate| {
            let mut at = matches.iter().flat_map(|r| &r.champions)
                .filter(|c| position.is_none() || c.position == position)
                .filter_map(|c| c.level_times[gate]).collect::<Vec<_>>();
            (clock(median(&mut at)), at.len())
        }).collect::<Vec<_>>();
        let mut last = matches.iter().flat_map(|r| &r.champions)
            .filter(|c| position.is_none() || c.position == position)
            .map(|c| f32::from(c.level)).collect::<Vec<_>>();
        if last.is_empty() { continue; }
        println!("  {name}: level 6 at {} ({}), 11 at {} ({}), 16 at {} ({}); final level median {:.0}",
            times[0].0, times[0].1, times[1].0, times[1].1, times[2].0, times[2].1,
            median(&mut last).unwrap_or(0.0));
    }
    for (name, tier) in [("outer", 0u8), ("inner", 1), ("last", 2)] {
        let mut firsts = matches.iter().filter_map(|r| r.tower_kills.iter()
            .filter(|kill| kill.tier == tier).map(|kill| kill.at).reduce(f32::min))
            .collect::<Vec<_>>();
        let mut all = matches.iter().flat_map(|r| r.tower_kills.iter()
            .filter(|kill| kill.tier == tier).map(|kill| kill.at)).collect::<Vec<_>>();
        println!("  {name} tower: first falls at median {} (in {} matches); every fall median {} ({} falls)",
            clock(median(&mut firsts)), firsts.len(), clock(median(&mut all)), all.len());
    }
    if rush { rush_spread(&matches); }
    if duel_format() { duel_endings(&matches); }
    if !rush {
        rifts(&matches);
        gold_lead(&matches);
        portal_duels(&matches);
    }
    if let Some(gold) = head_start() {
        let won = matches.iter().filter(|r| r.winner == Some((r.seed & 1) as u8))
            .collect::<Vec<_>>();
        let mut lengths = won.iter().map(|r| r.seconds).collect::<Vec<_>>();
        println!("  head start of {gold} gold a champion: that side won {} of {}, median {} when \
            it won", won.len(), matches.len(), clock(median(&mut lengths)));
    }
    let skills = skills();
    if skills[0] != skills[1] {
        // Seeds alternate which side the stronger bots play.
        let strong = |report: &MatchReport| {
            let blue_strong = (report.seed & 1 == 1) != (skills[0] > skills[1]);
            if blue_strong { 0 } else { 1 }
        };
        let won = matches.iter().filter(|r| r.winner == Some(strong(r))).collect::<Vec<_>>();
        let mut lengths = won.iter().map(|r| r.seconds).collect::<Vec<_>>();
        println!("  uneven bots ({:.2} against {:.2}): the stronger side won {} of {}, median {} \
            when it won", skills[0].max(skills[1]), skills[0].min(skills[1]), won.len(),
            matches.len(), clock(median(&mut lengths)));
        // Where the stronger side's edge comes from, a match.
        let count = matches.len().max(1) as f32;
        let side = |strong_side: bool, of: &dyn Fn(&MatchReport, u8) -> f32| matches.iter()
            .map(|r| of(r, if strong_side { strong(r) } else { 1 - strong(r) })).sum::<f32>() / count;
        let per = |pick: fn(&party::pet_arena::ChampionReport) -> f32| move |r: &MatchReport, team: u8|
            r.champions.iter().filter(|c| c.team == team).map(pick).sum::<f32>();
        let rows: [(&str, Box<dyn Fn(&MatchReport, u8) -> f32>); 8] = [
            ("takedowns", Box::new(per(|c| c.takedowns as f32))),
            ("deaths", Box::new(per(|c| f32::from(c.deaths)))),
            ("last hits", Box::new(per(|c| f32::from(c.last_hits)))),
            ("damage to champions", Box::new(per(|c| c.tally[0]))),
            ("damage to structures", Box::new(per(|c| c.tally[2]))),
            ("gold at 8:00", Box::new(|r, team| r.gold_at_eight
                .map_or(0.0, |gold| gold[usize::from(team)] as f32))),
            ("Rifts taken", Box::new(|r, team| r.rifts.iter()
                .filter(|rift| rift.team == Some(team)).count() as f32)),
            ("towers taken", Box::new(|r, team| r.tower_kills.iter()
                .filter(|kill| kill.team != team).count() as f32)),
        ];
        for (name, of) in rows.iter() {
            println!("    {name}: stronger {:.1}, weaker {:.1}", side(true, of.as_ref()),
                side(false, of.as_ref()));
        }
    }
    economy(&matches);
    champion_table(&matches);
    for report in matches.iter().filter(|report| report.timed_out) {
        let fallen = [0u8, 1].map(|team| report.tower_kills.iter()
            .filter(|kill| kill.team == team).count());
        let last = report.tower_kills.iter().map(|kill| kill.at).reduce(f32::max);
        println!("    hard stop (seed {}): Crowns {:.0}/{:.0}, towers lost {}/{}, last tower fell at {}",
            report.seed, report.crown_hp[0], report.crown_hp[1], fallen[0], fallen[1], clock(last));
    }
    let ended_early = matches.iter().filter(|r| r.seconds < 600.0).count();
    let overtime = matches.iter().filter(|r| r.seconds >= 22.0 * 60.0).count();
    println!("  ended before 10:00: {}; reached overtime (22:00): {}; reached the hard stop: {}",
        ended_early, if rush { 0 } else { overtime }, timeouts);
}

/// Rush is short enough that the middle of a figure hides its shape: the
/// share of matches ending in each half minute, and the spread of when the
/// first tower of each tier and the last one of a match fall.
fn rush_spread(matches: &[&MatchReport]) {
    let count = matches.len().max(1) as f32;
    let mut buckets = BTreeMap::new();
    for report in matches { *buckets.entry((report.seconds / 30.0) as u32).or_insert(0u32) += 1; }
    println!("  ending in each half minute: {}", buckets.iter().map(|(bucket, ended)|
        format!("{} {:.0}%", clock(Some(*bucket as f32 * 30.0)), *ended as f32 * 100.0 / count))
        .collect::<Vec<_>>().join(", "));
    let spread = |name: &str, mut at: Vec<f32>| {
        at.sort_by(f32::total_cmp);
        let quartile = |share: f32| clock(at.get(((at.len().max(1) - 1) as f32 * share).round()
            as usize).copied());
        println!("  {name}: in {} of {} matches; earliest {}, quartiles {} / {} / {}, latest {}",
            at.len(), matches.len(), quartile(0.0), quartile(0.25), quartile(0.5), quartile(0.75),
            quartile(1.0));
    };
    for (name, tier) in [("first outer tower", 0u8), ("first inner tower", 1)] {
        spread(name, matches.iter().filter_map(|r| r.tower_kills.iter()
            .filter(|kill| kill.tier == tier).map(|kill| kill.at).reduce(f32::min)).collect());
    }
    spread("seconds from the first tower to the end", matches.iter().filter_map(|r|
        r.tower_kills.iter().map(|kill| kill.at).reduce(f32::min).map(|at| r.seconds - at))
        .collect());
    let towers = matches.iter().map(|r| r.tower_kills.len()).sum::<usize>();
    println!("  towers broken {:.1} a match", towers as f32 / count);
}

/// How a Duel ends: on a Crown or at the stop, whether the first knock-out
/// and the first tower went to the winner, and mirror matches by champion.
fn duel_endings(matches: &[&MatchReport]) {
    let count = matches.len().max(1) as f32;
    let crowns = matches.iter().filter(|r| !r.timed_out).count();
    println!("  ended on a Crown {} ({:.0}%), at the stop {}", crowns,
        crowns as f32 * 100.0 / count, matches.len() - crowns);
    let first_tower = matches.iter().filter_map(|r| {
        let kill = r.tower_kills.iter().min_by(|a, b| a.at.total_cmp(&b.at))?;
        Some((1 - kill.team, r.winner?))
    }).collect::<Vec<_>>();
    println!("  the side that broke the first tower won {} of {}",
        first_tower.iter().filter(|(taker, winner)| taker == winner).count(), first_tower.len());
    let mut second = matches.iter().filter_map(|r| {
        let mut at = r.tower_kills.iter().map(|kill| kill.at).collect::<Vec<_>>();
        at.sort_by(f32::total_cmp);
        at.get(1).copied()
    }).collect::<Vec<_>>();
    println!("  a match's second tower falls at median {} (in {} matches)",
        clock(median(&mut second)), second.len());
    let mirrors = matches.iter().filter(|r| r.champions.len() == 2
        && r.champions[0].champion == r.champions[1].champion).collect::<Vec<_>>();
    if mirrors.is_empty() { return; }
    println!("  mirror matches by champion (blue wins / red wins / no winner):");
    for champion in 0..CHAMPIONS.len() {
        let of = mirrors.iter().filter(|r| r.champions[0].champion == champion).collect::<Vec<_>>();
        if of.is_empty() { continue; }
        let mut lengths = of.iter().map(|r| r.seconds).collect::<Vec<_>>();
        println!("    {:<10} {:>3} / {:>3} / {:>2}  median {}", CHAMPIONS[champion],
            of.iter().filter(|r| r.winner == Some(0)).count(),
            of.iter().filter(|r| r.winner == Some(1)).count(),
            of.iter().filter(|r| r.winner.is_none()).count(), clock(median(&mut lengths)));
    }
}

/// How the Crown Rift went: openings, how many both teams stood in, how
/// long a capture took, and whether winning the first one wins the match.
fn rifts(matches: &[&MatchReport]) {
    let openings = matches.iter().flat_map(|r| &r.rifts).collect::<Vec<_>>();
    let contested = openings.iter().filter(|rift| rift.contested).count();
    let captured = openings.iter().filter(|rift| rift.captured.is_some()).count();
    let mut taken = openings.iter()
        .filter_map(|rift| rift.captured.map(|at| at - rift.opened)).collect::<Vec<_>>();
    println!("  Rift: {:.1} openings a match, {} of {} contested by both teams, {} captured, \
        median {} from opening to capture", openings.len() as f32 / matches.len().max(1) as f32,
        contested, openings.len(), captured, clock(median(&mut taken)));
    for nth in 0..4 {
        let mut at = matches.iter().filter_map(|r| r.rifts.get(nth)?.captured)
            .collect::<Vec<_>>();
        let count = at.len();
        println!("    capture {} at median {} ({count} matches)", nth + 1, clock(median(&mut at)));
    }
    let firsts = matches.iter().filter_map(|r| Some((r.rifts.first()?.team?, r.winner?)))
        .collect::<Vec<_>>();
    let won = firsts.iter().filter(|(rift, winner)| rift == winner).count();
    println!("    the team that took the first Rift won {won} of {} matches (design 55 to 62%)",
        firsts.len());
    let swept = matches.iter().filter(|r| {
        let teams = r.rifts.iter().filter_map(|rift| rift.team).collect::<Vec<_>>();
        teams.len() >= 2 && teams.iter().all(|team| *team == teams[0])
    }).count();
    println!("    one team took every Rift (two or more) in {swept} matches");
}

/// Party contests: how often the portal duel happens, who goes, how long
/// it runs and whether winning one wins the match.
fn portal_duels(matches: &[&MatchReport]) {
    let duels = matches.iter().flat_map(|r| r.portal_duels.iter().map(move |duel| (*r, duel)))
        .collect::<Vec<_>>();
    let lapses = matches.iter().map(|r| r.portal_lapses).sum::<u32>();
    let with = matches.iter().filter(|r| !r.portal_duels.is_empty()).count();
    let lengths = duels.iter().map(|(_, duel)| duel.seconds).collect::<Vec<_>>();
    let longest = lengths.iter().copied().reduce(f32::max).unwrap_or(0.0);
    let shortest = lengths.iter().copied().reduce(f32::min).unwrap_or(0.0);
    let band = |low: f32, high: f32| lengths.iter().filter(|s| **s >= low && **s < high).count();
    let bands = [band(0.0, 10.0), band(10.0, 15.0), band(15.0, 20.0), band(20.0, 24.9)];
    let capped = duels.iter().filter(|(_, duel)| duel.seconds >= 24.9).count();
    let draws = duels.iter().filter(|(_, duel)| duel.winner.is_none()).count();
    println!("  portal duels: {:.2} a match ({} in {} matches, most in one {}), {} matches with \
        none; waits nobody answered {:.2} a match", duels.len() as f32 / matches.len().max(1) as f32,
        duels.len(), matches.len(),
        matches.iter().map(|r| r.portal_duels.len()).max().unwrap_or(0), matches.len() - with,
        lapses as f32 / matches.len().max(1) as f32);
    println!("    a duel lasts mean {:.1} s, median {:.1} s, shortest {shortest:.1} s, longest \
        {longest:.1} s; {} ended by a fall, {capped} at the cap, {draws} drawn",
        mean(&lengths).unwrap_or(0.0), median(&mut lengths.clone()).unwrap_or(0.0),
        duels.len() - capped);
    println!("    ended under 10 s {}, 10 to 15 s {}, 15 to 20 s {}, 20 s to the cap {}",
        bands[0], bands[1], bands[2], bands[3]);
    let knocked = duels.iter().filter(|(_, duel)| duel.knocked_off).count();
    let early = duels.iter().filter(|(_, duel)| duel.knocked_off && duel.seconds < 15.0).count();
    println!("    ended by a strike {knocked} ({early} of them before 15 s), by the platform \
        leaving {}", duels.len() - capped - knocked);
    let mut went = [0usize; 5];
    for (report, duel) in &duels {
        for seat in duel.seats {
            let position = report.champions.iter().find(|c| c.seat == seat)
                .and_then(|c| c.position);
            went[position.unwrap_or(4).min(4)] += 1;
        }
    }
    println!("    who went: solo laner {}, carry {}, support {}, roamer {}, unseated {}",
        went[0], went[1], went[2], went[3], went[4]);
    for nth in 0..4 {
        let mut at = matches.iter().filter_map(|r| r.portal_duels.get(nth).map(|duel| duel.at))
            .collect::<Vec<_>>();
        if at.is_empty() { break; }
        let count = at.len();
        println!("    duel {} ends at median {} ({count} matches)", nth + 1, clock(median(&mut at)));
    }
    let team_of = |report: &MatchReport, seat: u8| report.champions.iter()
        .find(|c| c.seat == seat).map(|c| c.team);
    let decided = duels.iter().filter_map(|(report, duel)|
        Some((team_of(report, duel.winner?)?, report.winner?))).collect::<Vec<_>>();
    let won = decided.iter().filter(|(duel, winner)| duel == winner).count();
    println!("    the team of a duel's winner won the match after {won} of {} decided duels",
        decided.len());
    let firsts = matches.iter().filter_map(|r| {
        let duel = r.portal_duels.first()?;
        Some((team_of(r, duel.winner?)?, r.winner?))
    }).collect::<Vec<_>>();
    let won = firsts.iter().filter(|(duel, winner)| duel == winner).count();
    println!("    the team that won a match's first duel won {won} of {} matches", firsts.len());
    let more = matches.iter().filter_map(|r| {
        let wins = [0u8, 1].map(|team| r.portal_duels.iter()
            .filter(|duel| duel.winner.and_then(|seat| team_of(r, seat)) == Some(team)).count());
        (wins[0] != wins[1]).then_some((u8::from(wins[1] > wins[0]), r.winner?))
    }).collect::<Vec<_>>();
    let won = more.iter().filter(|(duels, winner)| duels == winner).count();
    println!("    the team that won more duels won {won} of {} matches", more.len());
}

fn gold_lead(matches: &[&MatchReport]) {
    println!("  win rate by a team's gold lead at 8:00:");
    for (name, low, high) in [("under 500 (even)", 0.0, 500.0), ("500 to 1,500", 500.0, 1500.0),
        ("1,500 to 2,500", 1500.0, 2500.0), ("over 2,500", 2500.0, f32::MAX)] {
        let bucket = matches.iter().filter_map(|report| {
            let gold = report.gold_at_eight?;
            let lead = (gold[0] as f32 - gold[1] as f32).abs();
            let leader = if gold[0] >= gold[1] { 0 } else { 1 };
            (lead >= low && lead < high).then_some((report.winner == Some(leader), report.seconds))
        }).collect::<Vec<_>>();
        let won = bucket.iter().filter(|(won, _)| *won).count();
        let lengths = bucket.iter().map(|(_, seconds)| *seconds).collect::<Vec<_>>();
        println!("    {name}: {} matches, leader won {}, mean length {}", bucket.len(), won,
            clock(mean(&lengths)));
    }
}

/// Gold, levels and items by seat and minute, against the design's table.
fn economy(matches: &[&MatchReport]) {
    // Only the four-a-side Clash has seats; smaller sizes are read as one group.
    let seated = matches.iter().flat_map(|r| &r.champions).any(|c| c.position.is_some());
    let seats = if seated {
        vec![("solo laner", Some(0)), ("carry", Some(1)), ("support", Some(2)), ("roamer", Some(3))]
    } else { vec![("any seat", None)] };
    let fits = move |at: Option<usize>, position: Option<usize>| !seated || at == position;
    let sample = |position: Option<usize>, minute: usize| matches.iter().flat_map(move |report| {
        report.champions.iter().enumerate().filter(move |(_, c)| fits(c.position, position))
            .filter_map(move |(index, _)| report.minutes.get(minute - 1).map(|row| row[index]))
    }).collect::<Vec<_>>();
    println!("  gold earned and level by minute (mean over champions still playing; design's solo \
        laner: 2 800, 4 1,360, 5 1,660, 7 2,300, 9 2,980, 11 3,740, 13 4,550, 15 5,380, 17 6,200, \
        20 7,430):");
    for &(name, position) in &seats {
        let cells = [2usize, 4, 5, 7, 9, 11, 13, 15, 17, 20].iter().filter_map(|minute| {
            let rows = sample(position, *minute);
            let gold = mean(&rows.iter().map(|row| row.earned as f32).collect::<Vec<_>>())?;
            let level = mean(&rows.iter().map(|row| f32::from(row.level)).collect::<Vec<_>>())?;
            Some(format!("{minute} {gold:.0}/L{level:.1}"))
        }).collect::<Vec<_>>();
        println!("    {name}: {}", cells.join(", "));
    }
    for &(name, position) in &seats {
        let rates = matches.iter().flat_map(|report| report.champions.iter()
            .filter(move |c| fits(c.position, position))
            .map(|c| f32::from(c.last_hits) / (report.seconds / 60.0))).collect::<Vec<_>>();
        let (hits, near) = matches.iter().flat_map(|report| report.champions.iter()
            .filter(move |c| fits(c.position, position)))
            .fold((0u32, 0u32), |sum, c| (sum.0 + u32::from(c.last_hits), sum.1 + c.pets_near));
        println!("    {name}: {:.1} last hits a minute, {:.0}% of the lane pets that fell near it",
            mean(&rates).unwrap_or(0.0), 100.0 * hits as f32 / near.max(1) as f32);
    }
    for &(name, position) in &seats {
        let per_minute = |of: fn(&party::pet_arena::ChampionReport) -> u32| mean(&matches.iter()
            .flat_map(|report| report.champions.iter().filter(move |c| fits(c.position, position))
                .map(move |c| of(c) as f32 / (report.seconds / 60.0))).collect::<Vec<_>>())
            .unwrap_or(0.0);
        println!("    {name}: lane pets pay {:.0} gold and {:.0} experience a minute",
            per_minute(|c| c.pet_gold), per_minute(|c| c.pet_xp));
    }
    println!("  finished items held (mean), design 7:00 one, 11:00 two, 15:00 three, 20:00 four:");
    for &(name, position) in &seats {
        let cells = [7usize, 11, 15, 20].iter().filter_map(|minute| {
            let rows = sample(position, *minute);
            let held = mean(&rows.iter().map(|row| f32::from(row.finished)).collect::<Vec<_>>())?;
            Some(format!("{minute}:00 {held:.1} ({})", rows.len()))
        }).collect::<Vec<_>>();
        println!("    {name}: {}", cells.join(", "));
    }
    for (name, nth) in [("first", 0usize), ("second", 1), ("third", 2), ("fourth", 3)] {
        let mut at = matches.iter().flat_map(|r| &r.champions)
            .filter_map(|c| c.finished_at.get(nth).copied()).collect::<Vec<_>>();
        let bought = at.len();
        println!("    {name} finished item bought at median {} ({bought} champions)",
            clock(median(&mut at)));
    }
    let full_early = matches.iter().filter(|report| report.minutes.get(16)
        .is_some_and(|row| row.iter().any(|sample| sample.slots >= 6 && sample.finished >= 5)))
        .count();
    let long = matches.iter().filter(|report| report.minutes.len() >= 17).count();
    println!("  a bot holds boots and five finished items before 17:00 in {full_early} of {long} \
        matches that reached 17:00");
    let finished = |items: &[u8]| items.iter().filter(|slot| **slot > 0)
        .map(|slot| usize::from(*slot) - 1)
        .filter(|item| ITEMS[*item].tier == ItemTier::Finished).collect::<Vec<_>>();
    let mut ends = matches.iter().flat_map(|r| &r.champions)
        .map(|c| finished(&c.items).len() as f32).collect::<Vec<_>>();
    println!("  finished items at the end: mean {:.1}, median {:.0}",
        mean(&ends).unwrap_or(0.0), median(&mut ends).unwrap_or(0.0));
    if !seated { return; }
    let carries = matches.iter().filter_map(|report| {
        let seconds = report.champions.iter().filter(|c| c.position == Some(1))
            .map(|c| finished(&c.items).get(1).copied()).collect::<Vec<_>>();
        (seconds.len() == 2 && seconds.iter().all(Option::is_some)).then(|| seconds[0] != seconds[1])
    }).collect::<Vec<_>>();
    println!("  the two Carries hold different second items in {} of {} matches",
        carries.iter().filter(|differ| **differ).count(), carries.len());
}

/// What a champion following its recommended build holds at a level: the
/// opening component, then a mid-tier item and parts, then finished items.
fn duel_items(champion: usize, level: u8, defence: bool) -> Vec<usize> {
    let build = recommended_build(champion, None);
    let mid = |item: usize| ITEMS[item].builds_from[0];
    match level {
        0..=5 => vec![build.start],
        6..=10 => vec![mid(build.core[0]), ITEMS[build.core[0]].builds_from[1], TRAIL_BOOTS],
        11..=15 => vec![build.core[0], mid(build.core[1]), ITEMS[build.core[1]].builds_from[1],
            TRAIL_BOOTS],
        _ => {
            let mut items = build.core.iter().copied()
                .filter(|item| defence || ITEMS[*item].class != "Defence").take(4)
                .collect::<Vec<_>>();
            items.push(build.boots);
            items
        }
    }
}
/// One staged duel: who won (0 or 1) and after how many seconds.
fn duel(champions: [usize; 2], level: u8, ultimates: bool, items: Option<bool>, gap: f32,
    seed: u64) -> Option<(usize, f32)> {
    let held = champions.map(|champion| -> &'static [usize] {
        items.map_or(Vec::new(), |defence| duel_items(champion, level, defence)).leak()
    });
    let mut game = PetArena::new_duel(DuelSetup { champions, level, items: held, gap, ultimates,
        at: (STAGE.0 - gap / 2.0, STAGE.1) }, seed);
    let start = game.report().seconds;
    let mut events = Vec::new();
    for _ in 0..(120.0 / TICK) as usize {
        let inputs = [(0u8, game.duel_input(0, ultimates)), (1u8, game.duel_input(1, ultimates))];
        game.step(&inputs, TICK, &mut events);
        if let Some(event) = events.iter().find(|event| event["kind"] == "pet_arena_ko") {
            let loser = event["victim"].as_u64().unwrap_or(0) as usize;
            return Some((1 - loser, game.report().seconds - start));
        }
        events.clear();
    }
    None
}
fn duel_seconds(champion: usize, level: u8, ultimates: bool, items: Option<bool>, gap: f32)
    -> Option<f32> {
    duel([champion; 2], level, ultimates, items, gap, 7).map(|(_, seconds)| seconds)
}
/// Every pair in a one-lane duel to the first knock-out with recommended
/// items, from several starting gaps, seeds and both sides.
fn round_robin(runs: usize, threads: usize) {
    let count = CHAMPIONS.len();
    let levels = [3u8, 6, 11, 16];
    let pairs = (0..count).flat_map(|a| (a + 1..count).map(move |b| (a, b))).collect::<Vec<_>>();
    let mut results = Vec::new();
    std::thread::scope(|scope| {
        let handles = (0..threads).map(|thread| {
            let pairs = &pairs;
            scope.spawn(move || pairs.iter().skip(thread).step_by(threads).map(|&(a, b)| {
                let wins = levels.map(|level| {
                    let mut wins = [0u32; 2];
                    for run in 0..runs {
                        let gap = 2.5 + 0.9 * (run % 7) as f32;
                        let swapped = run % 2 == 1;
                        let champions = if swapped { [b, a] } else { [a, b] };
                        if let Some((winner, _)) = duel(champions, level, level >= 6, Some(true),
                            gap, spread(run as u64)) {
                            wins[usize::from((winner == 1) != swapped)] += 1;
                        }
                    }
                    wins
                });
                (a, b, wins)
            }).collect::<Vec<_>>())
        }).collect::<Vec<_>>();
        for handle in handles { results.extend(handle.join().unwrap()); }
    });
    println!("Round robin: {runs} duels a pair at each of levels 3, 6, 11 and 16, recommended items, \
        ultimates from level 6. Share of decided duels won.");
    println!("{:<10} {:>6} {:>6} {:>6} {:>6} {:>7}", "champion", "L3", "L6", "L11", "L16", "overall");
    for champion in 0..count {
        let mut cells = Vec::new();
        let mut total = [0u32; 2];
        for level in 0..levels.len() {
            let mut tally = [0u32; 2];
            for (a, b, wins) in &results {
                if *a == champion { tally[0] += wins[level][0]; tally[1] += wins[level][1]; }
                if *b == champion { tally[0] += wins[level][1]; tally[1] += wins[level][0]; }
            }
            total[0] += tally[0];
            total[1] += tally[1];
            cells.push(format!("{:>5.0}%", 100.0 * tally[0] as f32 / (tally[0] + tally[1]).max(1) as f32));
        }
        println!("{:<10} {} {:>6.0}%", CHAMPIONS[champion], cells.join(" "),
            100.0 * total[0] as f32 / (total[0] + total[1]).max(1) as f32);
    }
    println!("Pairings beyond 75 to 25 over all four levels:");
    for (a, b, wins) in &results {
        let won = wins.iter().map(|w| w[0]).sum::<u32>();
        let lost = wins.iter().map(|w| w[1]).sum::<u32>();
        let share = won as f32 / (won + lost).max(1) as f32;
        if !(0.25..=0.75).contains(&share) {
            let (winner, loser, share) = if share > 0.5 { (a, b, share) } else { (b, a, 1.0 - share) };
            println!("  {} beats {} {:.0}%", CHAMPIONS[*winner], CHAMPIONS[*loser], share * 100.0);
        }
    }
}
/// Win rate by champion and by the seat it played, over the pacing run's
/// distinct matches.
fn champion_table(matches: &[&MatchReport]) {
    let seats = ["Top", "Carry", "Support", "Roamer", "any"];
    println!("Champions: wins of picks, by seat");
    println!("{:<10} {:>12} {:>12} {:>12} {:>12} {:>14} {:>6} {:>6}", "champion", seats[0], seats[1],
        seats[2], seats[3], "all", "K/D", "level");
    for champion in 0..CHAMPIONS.len() {
        let mut tally = [[0u32; 2]; 5];
        let (mut kills, mut deaths, mut levels) = (0u32, 0u32, 0u32);
        for report in matches {
            for row in report.champions.iter().filter(|row| row.champion == champion) {
                let won = usize::from(report.winner == Some(row.team));
                for seat in [row.position.unwrap_or(4).min(4), 4] {
                    tally[seat][0] += 1;
                    tally[seat][1] += won as u32;
                }
                kills += row.takedowns.max(0) as u32;
                deaths += u32::from(row.deaths);
                levels += u32::from(row.level);
            }
        }
        let cell = |row: [u32; 2]| if row[0] == 0 { format!("{:>12}", "") }
            else { format!("{:>4.0}% of {:<4}", 100.0 * row[1] as f32 / row[0] as f32, row[0]) };
        println!("{:<10} {} {} {} {} {:>14} {:>6.2} {:>6.1}", CHAMPIONS[champion], cell(tally[0]),
            cell(tally[1]), cell(tally[2]), cell(tally[3]), cell(tally[4]),
            kills as f32 / deaths.max(1) as f32, levels as f32 / tally[4][0].max(1) as f32);
    }
    println!("Seats: the champion against each champion in the same seat on the other team (wins of matches), then a match's gold, last hits, takedowns, deaths and assists, damage to champions, damage taken, damage to structures and seconds in the Rift circle");
    for seat in 0..4 {
        let mut rows = std::collections::BTreeMap::<usize, (std::collections::BTreeMap<usize, [u32; 2]>, [u32; 6], [f32; 4])>::new();
        for report in matches {
            let held = |team: u8| report.champions.iter()
                .find(|row| row.team == team && row.position == Some(seat));
            let (Some(blue), Some(red)) = (held(0), held(1)) else { continue };
            for (own, other) in [(blue, red), (red, blue)] {
                let entry = rows.entry(own.champion).or_default();
                let cell = entry.0.entry(other.champion).or_default();
                cell[0] += 1;
                cell[1] += u32::from(report.winner == Some(own.team));
                for (slot, value) in [1, own.earned, u32::from(own.last_hits),
                    own.takedowns.max(0) as u32, u32::from(own.deaths), u32::from(own.assists)]
                    .into_iter().enumerate() {
                    entry.1[slot] += value;
                }
                for slot in 0..4 { entry.2[slot] += own.tally[slot]; }
            }
        }
        for (champion, (against, sums, tally)) in rows {
            let picks = sums[0].max(1) as f32;
            println!("  {:<7} {:<10} {}; gold {:.0}, last hits {:.0}, {:.1}/{:.1}/{:.1}; dealt {:.0}, taken {:.0}, structures {:.0}, Rift {:.0} s", seats[seat],
                CHAMPIONS[champion], against.iter().map(|(other, cell)| format!("{} {} of {}",
                    CHAMPIONS[*other], cell[1], cell[0])).collect::<Vec<_>>().join(", "),
                sums[1] as f32 / picks, sums[2] as f32 / picks, sums[3] as f32 / picks,
                sums[4] as f32 / picks, sums[5] as f32 / picks, tally[0] / picks, tally[1] / picks,
                tally[2] / picks, tally[3] / picks);
        }
    }
}
fn duels(items: bool) {
    println!("Mirror duels, seconds to a knock-out, both using everything, mean of four starting gaps{}",
        if items { " (each holding its recommended build for the level; L16 is four finished \
            items, 16nd the same with no Defence item)" } else { " (no items)" });
    println!("{:<10} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}", "champion", "L1", "L6",
        "L6+R", "L11", "L11+R", "L16", "L16+R", "16nd+R");
    let mut columns = vec![Vec::new(); 8];
    for champion in 0..CHAMPIONS.len() {
        let cell = |level: u8, ultimates: bool, defence: bool| {
            let times = [2.5f32, 4.0, 5.5, 7.0].iter()
                .filter_map(|gap| duel_seconds(champion, level, ultimates,
                    items.then_some(defence), *gap))
                .collect::<Vec<_>>();
            mean(&times)
        };
        let cells = [cell(1, false, true), cell(6, false, true), cell(6, true, true),
            cell(11, false, true), cell(11, true, true), cell(16, false, true),
            cell(16, true, true), cell(16, true, false)];
        for (column, cell) in columns.iter_mut().zip(cells) {
            if let Some(seconds) = cell { column.push(seconds); }
        }
        println!("{:<10} {}", CHAMPIONS[champion], cells.iter()
            .map(|cell| cell.map_or(format!("{:>8}", "none"), |s| format!("{s:>8.1}")))
            .collect::<Vec<_>>().join(" "));
    }
    println!("{:<10} {}", "mean", columns.iter()
        .map(|column| mean(column).map_or(format!("{:>8}", "none"), |s| format!("{s:>8.1}")))
        .collect::<Vec<_>>().join(" "));
}
/// What a champion on its recommended build holds at a level; from level
/// 17 all five items and the finished boots.
fn held_at(champion: usize, level: u8) -> Vec<usize> {
    if level < 17 { return duel_items(champion, level, true); }
    let build = recommended_build(champion, None);
    build.core.iter().copied().chain([build.boots]).collect()
}
/// A champion that fell behind: its first two items and plain boots.
fn two_items(champion: usize) -> Vec<usize> {
    let build = recommended_build(champion, None);
    vec![build.core[0], build.core[1], TRAIL_BOOTS]
}
type Staged = (usize, u8, Vec<usize>);
struct Fight {
    /// When the victim went down.
    seconds: Option<f32>,
    attackers_down: usize,
    /// Damage the victim took through health and shields, over its maximum health.
    soaked: f32,
    /// The share of its maximum health gone three seconds after the first hit.
    burst: f32,
}
/// Where the staged fights of `survival`, `progression` and `fight` are held: open ground beside
/// the bottom lane between the stream and the boards, clear of the snow piles, the frozen stream
/// and every tower. Duels stand there too.
const STAGE: (f32, f32) = (-9.5, 32.0);
/// `CROWNFALL_STAGE=x,z` holds the staged fights somewhere else.
fn stage_at() -> (f32, f32) {
    std::env::var("CROWNFALL_STAGE").ok().and_then(|value| {
        let (x, z) = value.split_once(',')?;
        Some((x.trim().parse().ok()?, z.trim().parse().ok()?))
    }).unwrap_or(STAGE)
}
/// Refuses a stage that puts anyone where the map would change the fight: hidden in a snow
/// pile, gliding on the stream, under a tower, or with a wall beside it or between two fighters.
fn check_stage(game: &PetArena, fighters: &[StagedFighter]) {
    use party::pet_arena::{BRUSH, JUNGLE_WALLS, PILE_RADIUS, TOWER_RANGE, crownfall_line_clear,
        on_stream};
    let view = game.snapshot();
    for (index, fighter) in fighters.iter().enumerate() {
        let (x, z) = fighter.at;
        let wall = JUNGLE_WALLS.iter().map(|&(x0, x1, z0, z1)|
            (x - x.clamp(x0, x1)).hypot(z - z.clamp(z0, z1))).fold(f32::MAX, f32::min);
        assert!(wall >= 3.0, "a staged fighter at ({x:.1}, {z:.1}) is {wall:.1} from a wall");
        for other in &fighters[index + 1..] {
            assert!(crownfall_line_clear(fighter.at, other.at),
                "a wall stands between staged fighters at {:?} and {:?}", fighter.at, other.at);
        }
        let pile = BRUSH.iter().map(|pile| (pile.0 - x).hypot(pile.1 - z)).fold(f32::MAX, f32::min);
        let tower = view["towers"].as_array().into_iter().flatten()
            .filter(|tower| tower["hp"].as_f64().unwrap_or(0.0) > 0.0)
            .map(|tower| (tower["x"].as_f64().unwrap_or(0.0) as f32 - x)
                .hypot(tower["z"].as_f64().unwrap_or(0.0) as f32 - z)).fold(f32::MAX, f32::min);
        assert!(pile >= PILE_RADIUS + 1.0 && !on_stream(x, z) && tower >= TOWER_RANGE + 1.0,
            "a staged fighter at ({x:.1}, {z:.1}) is {pile:.1} from a snow pile, {tower:.1} from a \
            tower, on the stream: {}", on_stream(x, z));
    }
}
/// The attackers' places: shoulder to shoulder in front of the victim, or with
/// `CROWNFALL_FOCUS_ARC=60` that many degrees apart on a circle round it (no further than 4, to
/// stay on clear ground), so one cone cannot catch them all.
fn stage(attackers: &[Staged], victim: &Staged, gap: f32) -> Vec<StagedFighter> {
    let arc = std::env::var("CROWNFALL_FOCUS_ARC").ok().and_then(|value| value.parse::<f32>().ok());
    let middle = (attackers.len() as f32 - 1.0) / 2.0;
    let victim_at = (stage_at().0 + gap / 2.0, stage_at().1);
    let mut fighters = attackers.iter().enumerate().map(|(index, (champion, level, items))| {
        let offset = index as f32 - middle;
        let at = match arc {
            Some(degrees) => {
                let (angle, reach) = (std::f32::consts::PI + (offset * degrees).to_radians(),
                    gap.min(4.0));
                (victim_at.0 + reach * angle.cos(), victim_at.1 + reach * angle.sin())
            }
            None => (stage_at().0 - gap / 2.0, stage_at().1 + 1.4 * offset),
        };
        StagedFighter { champion: *champion, level: *level, items: items.clone(), team: 0, at }
    }).collect::<Vec<_>>();
    fighters.push(StagedFighter { champion: victim.0, level: victim.1, items: victim.2.clone(),
        team: 1, at: victim_at });
    fighters
}
/// Everyone in `attackers` on one champion, all playing their kits and
/// nobody running, for up to two minutes.
fn fight(attackers: &[Staged], victim: &Staged, gap: f32, seed: u64) -> Fight {
    let fighters = stage(attackers, victim, gap);
    let seats = fighters.len() as u8;
    let target = seats - 1;
    let ultimates = fighters.iter().all(|fighter| fighter.level >= 6);
    let mut game = PetArena::new_stage(&fighters, ultimates, seed);
    check_stage(&game, &fighters);
    let health = game.staged_stats(target).map_or(1.0, |(stats, _)| stats.health);
    let start = game.report().seconds;
    let mut events = Vec::new();
    let mut result = Fight { seconds: None, attackers_down: 0, soaked: 0.0, burst: 0.0 };
    let mut first_hit = None;
    for _ in 0..(120.0 / TICK) as usize {
        let inputs = (0..seats).map(|seat| (seat, game.duel_input(seat, ultimates)))
            .collect::<Vec<_>>();
        game.step(&inputs, TICK, &mut events);
        let now = game.report().seconds - start;
        for event in events.drain(..) {
            match event["kind"].as_str().unwrap_or("") {
                "pet_arena_hit" if event["victim"] == target => {
                    let taken = (event["health_damage"].as_f64().unwrap_or(0.0)
                        + event["shield_damage"].as_f64().unwrap_or(0.0)) as f32;
                    result.soaked += taken / health;
                    let first = *first_hit.get_or_insert(now);
                    if now - first <= 3.0 {
                        result.burst += event["health_damage"].as_f64().unwrap_or(0.0) as f32
                            / health;
                    }
                }
                "pet_arena_ko" if event["victim"] == target => result.seconds = Some(now),
                "pet_arena_ko" => result.attackers_down += 1,
                _ => {}
            }
        }
        if result.seconds.is_some() || result.attackers_down == attackers.len() { break; }
    }
    result
}
const GAPS: [f32; 4] = [2.5, 4.0, 5.5, 7.0];
/// Bots aim with an error drawn from the match's seed, so one seed is one throw of the dice.
const SEEDS: [u64; 3] = [7, 8, 9];
const FIGHTS: usize = GAPS.len() * SEEDS.len();
/// A fight from four starting gaps on three seeds: mean seconds to the victim's
/// knock-out over the fights it lost, how many it lost, and the means of
/// what it soaked and of the opening three seconds.
fn fights(attackers: &[Staged], victim: &Staged) -> (Option<f32>, usize, f32, f32) {
    let all = GAPS.iter().flat_map(|gap| SEEDS.iter().map(|seed|
        fight(attackers, victim, *gap, *seed))).collect::<Vec<_>>();
    let times = all.iter().filter_map(|fight| fight.seconds).collect::<Vec<_>>();
    (mean(&times), times.len(), mean(&all.iter().map(|f| f.soaked).collect::<Vec<_>>()).unwrap(),
        mean(&all.iter().map(|f| f.burst).collect::<Vec<_>>()).unwrap())
}
fn seconds_cell(cell: (Option<f32>, usize, f32, f32)) -> String {
    match cell.0 {
        Some(seconds) if cell.1 == FIGHTS => format!("{seconds:>5.1} s"),
        Some(seconds) => format!("{seconds:>4.1}s*{}", cell.1),
        None => "  never".to_string(),
    }
}
const VOLTKIT: usize = 5;
const CINDERFOX: usize = 0;
const SHADEPAW: usize = 1;
const THORNHIDE: usize = 3;
/// How hard each champion is to bring down: what it has on paper at four
/// levels, and how long it stands against a Carry, a Caster and an
/// Assassin of its own level all on it.
fn survival() {
    let levels = [1u8, 6, 11, 16];
    println!("On paper, on the recommended build for the level: health, Armor, Resist, and the \
        physical and magic damage needed before shields and healing");
    for champion in 0..CHAMPIONS.len() {
        let cells = levels.map(|level| {
            let game = PetArena::new_stage(&[StagedFighter { champion, level,
                items: held_at(champion, level), team: 0, at: stage_at() }], true, 7);
            let stats = game.staged_stats(0).unwrap().0;
            format!("{:>4.0} {:>3.0} {:>3.0} {:>5.0} {:>5.0}", stats.health, stats.armor,
                stats.resist, stats.health / mitigation(stats.armor, 0.0),
                stats.health / mitigation(stats.resist, 0.0))
        });
        println!("  {:<10} {:<10} {}", CHAMPIONS[champion], class_of(champion).name(),
            cells.join(" | "));
    }
    for (label, team) in [("Voltkit, Cinderfox and Shadepaw", vec![VOLTKIT, CINDERFOX, SHADEPAW]),
        ("Voltkit alone", vec![VOLTKIT]), ("Cinderfox alone", vec![CINDERFOX])] {
        println!("Focused by {label} of its own level, everyone on the recommended build: \
            seconds to go down (mean of four starting gaps on three seeds; *n = went down in only n \
            of twelve), and the damage soaked as a multiple of maximum health");
        for champion in 0..CHAMPIONS.len() {
            let cells = levels.map(|level| {
                let attackers = team.iter().map(|attacker| (*attacker, level,
                    held_at(*attacker, level))).collect::<Vec<_>>();
                let cell = fights(&attackers, &(champion, level, held_at(champion, level)));
                format!("{} x{:.2}", seconds_cell(cell), cell.2)
            });
            println!("  {:<10} {}", CHAMPIONS[champion], cells.join(" | "));
        }
    }
}
/// What levels and items buy: each champion against a copy of itself at
/// level 1 and at level 18 with everything, then at level 18 against a
/// champion three levels and three items behind, and against Thornhide.
fn progression() {
    println!("One against one, both using everything, mean of four starting gaps on three seeds: \
        seconds until the second champion goes down (*n = in only n of twelve; never = it won all \
        twelve), and the share of its health gone three seconds after the first hit");
    println!("{:<10} {:>14} {:>14} {:>14} {:>14} {:>14} {:>14} {:>14}", "champion", "L1 mirror",
        "L18 mirror", "L18 v own L15", "v Voltkit L15", "v Thornh. L15", "v Thornh. L18",
        "v Voltkit L18");
    for champion in 0..CHAMPIONS.len() {
        let full = (champion, 18u8, held_at(champion, 18));
        let cells = [
            fights(&[(champion, 1, held_at(champion, 1))], &(champion, 1, held_at(champion, 1))),
            fights(&[full.clone()], &full),
            fights(&[full.clone()], &(champion, 15, two_items(champion))),
            fights(&[full.clone()], &(VOLTKIT, 15, two_items(VOLTKIT))),
            fights(&[full.clone()], &(THORNHIDE, 15, two_items(THORNHIDE))),
            fights(&[full.clone()], &(THORNHIDE, 18, held_at(THORNHIDE, 18))),
            fights(&[full.clone()], &(VOLTKIT, 18, held_at(VOLTKIT, 18))),
        ];
        println!("{:<10} {}", CHAMPIONS[champion], cells.iter()
            .map(|cell| format!("{} {:>4.0}%", seconds_cell(*cell), cell.3 * 100.0))
            .collect::<Vec<_>>().join("  "));
    }
}
const TIDEMINK: usize = 8;
/// A Carry with `support` beside it, the Carry focused by Cinderfox and
/// Shadepaw of their level while it and its support fight back: when the
/// Carry went down, and the shield its support gave it and kept for itself,
/// as shares of their maximum health.
fn shielded_fight(support: Option<usize>, level: u8, gap: f32, seed: u64)
    -> (Option<f32>, f32, f32) {
    let attackers = [CINDERFOX, SHADEPAW].map(|champion| (champion, level, held_at(champion, level)));
    let mut fighters = stage(&attackers, &(VOLTKIT, level, held_at(VOLTKIT, level)), gap);
    let carry_at = fighters[attackers.len()].at;
    if let Some(champion) = support {
        fighters.push(StagedFighter { champion, level, items: held_at(champion, level), team: 1,
            at: (carry_at.0 + 1.0, carry_at.1 + 1.6) });
    }
    let seats = fighters.len() as u8;
    let carry = attackers.len() as u64;
    let helper = carry + 1;
    let mut game = PetArena::new_stage(&fighters, level >= 6, seed);
    check_stage(&game, &fighters);
    let health = |seat: u64| game.staged_stats(seat as u8).map_or(1.0, |(stats, _)| stats.health);
    let (carry_health, helper_health) = (health(carry), health(helper));
    let start = game.report().seconds;
    let mut events = Vec::new();
    let (mut down, mut given, mut kept) = (None, 0.0, 0.0);
    for _ in 0..(60.0 / TICK) as usize {
        let inputs = (0..seats).map(|seat| (seat, game.focus_input(seat,
                (u64::from(seat) < carry).then_some(carry as u8), level >= 6)))
            .collect::<Vec<_>>();
        game.step(&inputs, TICK, &mut events);
        let now = game.report().seconds - start;
        for event in events.drain(..) {
            match event["kind"].as_str().unwrap_or("") {
                "pet_arena_support" if event["seat"] == helper => {
                    let shielded = event["shielded"].as_f64().unwrap_or(0.0) as f32;
                    if event["target"] == carry { given += shielded / carry_health; }
                    if event["target"] == helper { kept += shielded / helper_health; }
                }
                "pet_arena_ko" if event["victim"] == carry => down = Some(now),
                _ => {}
            }
        }
        if down.is_some() { break; }
    }
    (down, given, kept)
}
/// What a support's shield is worth in a staged fight: a Voltkit with no
/// support, with Hookbill and with Tidemink beside it.
fn shields() {
    let levels = [6u8, 11, 16];
    println!("A Voltkit focused by Cinderfox and Shadepaw of its level, with a support beside it \
        fighting back \
        (recommended builds, four starting gaps on three seeds): seconds until the Voltkit went \
        down (*n = in only n of twelve), the shield the support gave it and the shield the \
        support kept, as shares of their maximum health");
    println!("{:<10} {:>26} {:>26} {:>26}", "support", "L6", "L11", "L16");
    for (name, support) in [("none", None), ("Hookbill", Some(party::pet_arena::HOOKBILL)),
        ("Tidemink", Some(TIDEMINK))] {
        let cells = levels.map(|level| {
            let all = GAPS.iter().flat_map(|gap| SEEDS.iter()
                .map(move |seed| shielded_fight(support, level, *gap, *seed))).collect::<Vec<_>>();
            let times = all.iter().filter_map(|fight| fight.0).collect::<Vec<_>>();
            let seconds = seconds_cell((mean(&times), times.len(), 0.0, 0.0));
            let given = mean(&all.iter().map(|fight| fight.1).collect::<Vec<_>>()).unwrap();
            let kept = mean(&all.iter().map(|fight| fight.2).collect::<Vec<_>>()).unwrap();
            format!("{seconds} {:>4.0}% {:>4.0}%", given * 100.0, kept * 100.0)
        });
        println!("{name:<10} {}", cells.map(|cell| format!("{cell:>26}")).join(" "));
    }
}
/// One staged fight in full: `fight <champion> <level> <champion> <level>`
/// prints who went down and when, and what each side's damage was made of.
fn fight_breakdown(a: Staged, b: Staged) {
    let fighters = stage(&[a], &b, 4.0);
    let ultimates = fighters.iter().all(|fighter| fighter.level >= 6);
    let mut game = PetArena::new_stage(&fighters, ultimates, 7);
    check_stage(&game, &fighters);
    let start = game.report().seconds;
    let mut events = Vec::new();
    let mut dealt = [BTreeMap::<String, (f32, f32, u32)>::new(), BTreeMap::new()];
    let mut ended = None;
    for seat in 0..2u8 {
        let (stats, _) = game.staged_stats(seat).unwrap();
        println!("{} level {}: {:.0} health, {:.0} Armor, {:.0} Resist, {:.0} Attack, {:.0} Spell, \
            {:.2} attacks a second", CHAMPIONS[fighters[usize::from(seat)].champion],
            fighters[usize::from(seat)].level, stats.health, stats.armor, stats.resist,
            stats.attack, stats.spell, stats.attack_speed);
    }
    for _ in 0..(120.0 / TICK) as usize {
        let inputs = [(0u8, game.duel_input(0, ultimates)), (1u8, game.duel_input(1, ultimates))];
        game.step(&inputs, TICK, &mut events);
        let now = game.report().seconds - start;
        for event in events.drain(..) {
            match event["kind"].as_str().unwrap_or("") {
                "pet_arena_hit" => {
                    let seat = event["seat"].as_u64().unwrap_or(0) as usize;
                    let cast = match event["cast"].as_u64().unwrap_or(9) {
                        0 => "first ability", 1 => "second ability", 2 => "third ability",
                        3 => "ultimate", 4 => "basic attacks", 7 => "burns", 8 => "item effects",
                        _ => "passive",
                    };
                    let entry = dealt[seat.min(1)].entry(cast.to_string()).or_default();
                    entry.0 += event["health_damage"].as_f64().unwrap_or(0.0) as f32;
                    entry.1 += event["shield_damage"].as_f64().unwrap_or(0.0) as f32;
                    entry.2 += 1;
                }
                "pet_arena_ko" => ended = Some((event["victim"].as_u64().unwrap_or(0), now)),
                _ => {}
            }
        }
        if ended.is_some() { break; }
    }
    match ended {
        Some((victim, seconds)) => println!("{} went down after {seconds:.1} s; the other had {:.0} \
            health left", CHAMPIONS[fighters[victim as usize].champion],
            game.staged_stats(1 - victim as u8).unwrap().1),
        None => println!("nobody went down in two minutes"),
    }
    for seat in 0..2 {
        println!("{} dealt:", CHAMPIONS[fighters[seat].champion]);
        for (cast, (health, shield, hits)) in &dealt[seat] {
            println!("  {cast:<15} {health:>6.0} to health, {shield:>5.0} to shields, {hits} hits");
        }
    }
}
/// What one cast is worth: each ability's damage at the rank a bot holds at a level, after the target's
/// Armor or Resist, as a share of the target's health, against a Carry and a Frontline of the same
/// level on their recommended builds. No fight is played: this is the rules' own arithmetic.
fn casts() {
    use party::pet_arena::{DamageType, PIERCE_SHARE, THORNPIERCER, VOID_NEEDLE, ability_spec};
    let staged = |champion: usize, level: u8, items: &[usize]| {
        let game = PetArena::new_stage(&[StagedFighter { champion, level, items: items.to_vec(),
            team: 0, at: stage_at() }], true, 7);
        (game.staged_stats(0).unwrap().0, game.staged_ranks(0).unwrap())
    };
    let totals = |champion: usize, level: u8, items: &[usize]| staged(champion, level, items).0;
    let row = |name: &str, champion: usize, level: u8, items: Vec<usize>| {
        let (caster, ranks) = staged(champion, level, &items);
        let targets = [VOLTKIT, THORNHIDE].map(|target| totals(target, level, &held_at(target, level)));
        let share = |raw: f32, kind: DamageType| targets.map(|target| {
            let (defence, pierce) = match kind {
                DamageType::Physical => (target.armor, items.contains(&THORNPIERCER)),
                _ => (target.resist, items.contains(&VOID_NEEDLE)),
            };
            100.0 * raw * mitigation(defence, if pierce { PIERCE_SHARE } else { 0.0 }) / target.health
        });
        let mut cells = Vec::new();
        let basic = share(caster.attack, DamageType::Physical);
        cells.push(format!("basic {:>4.0} {:>3.0}%/{:>2.0}%", caster.attack, basic[0], basic[1]));
        for slot in 0..4 {
            let rank = ranks[slot];
            let spec = ability_spec(champion, slot);
            let raw = if rank == 0 { 0.0 } else { spec.damage_at(slot, rank, &caster) };
            if raw <= 0.0 { cells.push(format!("{:>19}", "-")); continue; }
            let landed = share(raw, spec.damage_type);
            cells.push(format!("{} {:>4.0} {:>3.0}%/{:>2.0}%", ["Q", "W", "E", "R"][slot], raw,
                landed[0], landed[1]));
        }
        println!("  {name:<22} {}", cells.join("  "));
    };
    println!("One cast: damage before defence, then the share of a Voltkit's and a Thornhide's health \
        it takes (same level, recommended builds). Zones and burns show one tick.");
    for level in [1u8, 6, 11, 16, 18] {
        let targets = [VOLTKIT, THORNHIDE].map(|target| totals(target, level, &held_at(target, level)));
        println!("Level {level}: Voltkit {:.0} health {:.0} Armor {:.0} Resist; Thornhide {:.0} health \
            {:.0} Armor {:.0} Resist", targets[0].health, targets[0].armor, targets[0].resist,
            targets[1].health, targets[1].armor, targets[1].resist);
        for champion in 0..CHAMPIONS.len() {
            row(CHAMPIONS[champion], champion, level, held_at(champion, level));
        }
    }
    // The owner's match of 2026-11-22: Runewisp in the Roamer seat at level 13 with a Trail
    // Knife, Fleet Skates, an Echo Bell and a Star Core.
    println!("As played on 2026-11-22 (level 13 targets on their builds):");
    row("Runewisp, as played", 2, 13, vec![2, 12, 28, 25]);
    row("Runewisp, build at 13", 2, 13, held_at(2, 13));
}
/// The share of its health a champion that stands still loses to another's
/// whole kit, `seconds` after the first hit lands: what a landed combo is worth.
fn burst_share(champions: [usize; 2], level: u8, seconds: f32) -> Option<f32> {
    let held = champions.map(|champion| -> &'static [usize] {
        duel_items(champion, level, true).leak()
    });
    let gap = 4.0;
    let mut game = PetArena::new_duel(DuelSetup { champions, level, items: held, gap,
        ultimates: true, at: (STAGE.0 - gap / 2.0, STAGE.1) }, 7);
    let mut events = Vec::new();
    let mut first = None;
    for _ in 0..(40.0 / TICK) as usize {
        let inputs = [(0u8, game.duel_input(0, true)), (1u8, Input::default())];
        game.step(&inputs, TICK, &mut events);
        events.clear();
        let report = game.report();
        let (health, full) = report.champions[1].health;
        if first.is_none() && health < full - 1.0 { first = Some(report.seconds); }
        if first.is_some_and(|at| report.seconds - at >= seconds) || health <= 0.0 {
            return Some(1.0 - health / full);
        }
    }
    None
}
fn bursts(seconds: f32, attacker: Option<usize>) {
    let attackers = (0..CHAMPIONS.len())
        .filter(|champion| attacker.map_or(class_of(*champion) == Class::Assassin,
            |attacker| attacker == *champion))
        .collect::<Vec<_>>();
    let levels = [6u8, 11, 16];
    println!("Burst: the share of its health a champion standing still loses in the {seconds:.1} s \
        after the attacker's first hit, both at the same level with recommended items.");
    println!("{:<10} {:<10} {:>6} {:>6} {:>6}", "attacker", "target", "L6", "L11", "L16");
    for &attacker in &attackers {
        for target in 0..CHAMPIONS.len() {
            if target == attacker { continue; }
            let cells = levels.map(|level| burst_share([attacker, target], level, seconds)
                .map_or(format!("{:>6}", "none"), |share| format!("{:>5.0}%", share * 100.0)));
            println!("{:<10} {:<10} {}", CHAMPIONS[attacker], CHAMPIONS[target], cells.join(" "));
        }
    }
}
/// One champion against every other, as the round robin plays them.
fn versus(champion: usize, runs: usize) {
    let levels = [3u8, 6, 11, 16];
    println!("{} against each champion: share of {runs} decided duels won at levels 3, 6, 11 \
        and 16, recommended items, ultimates from level 6.", CHAMPIONS[champion]);
    println!("{:<10} {:>6} {:>6} {:>6} {:>6} {:>7}", "against", "L3", "L6", "L11", "L16", "overall");
    for other in (0..CHAMPIONS.len()).filter(|other| *other != champion) {
        let mut total = [0u32; 2];
        let cells = levels.map(|level| {
            let mut wins = [0u32; 2];
            for run in 0..runs {
                let gap = 2.5 + 0.9 * (run % 7) as f32;
                let swapped = run % 2 == 1;
                let champions = if swapped { [other, champion] } else { [champion, other] };
                if let Some((winner, _)) = duel(champions, level, level >= 6, Some(true), gap,
                    spread(run as u64)) {
                    wins[usize::from((winner == 1) != swapped)] += 1;
                }
            }
            total[0] += wins[0];
            total[1] += wins[1];
            format!("{:>5.0}%", 100.0 * wins[0] as f32 / (wins[0] + wins[1]).max(1) as f32)
        });
        println!("{:<10} {} {:>6.0}%", CHAMPIONS[other], cells.join(" "),
            100.0 * total[0] as f32 / (total[0] + total[1]).max(1) as f32);
    }
}
fn towers() {
    println!("Alone under an enemy outer tower at level 1, standing still: seconds and shots to a knock-out");
    for champion in 0..CHAMPIONS.len() {
        // A duel is played on the bottom lane; red's outer tower stands at x = 16.
        let z = party::pet_arena::lane_path_z(1, 16.0);
        let mut game = PetArena::new_duel(DuelSetup { champions: [champion, champion], level: 1,
            items: [&[], &[]], gap: 60.0, ultimates: false, at: (11.0, z) }, 7);
        let start = game.report().seconds;
        let mut events = Vec::new();
        let (mut shots, mut seconds) = (0, None);
        for _ in 0..(60.0 / TICK) as usize {
            game.step(&[(0, Input::default()), (1, Input::default())], TICK, &mut events);
            shots += events.iter().filter(|event| event["kind"] == "crownfall_tower_shot"
                && event["target_seat"] == 0).count();
            if events.iter().any(|event| event["kind"] == "pet_arena_ko") {
                seconds = Some(game.report().seconds - start);
                break;
            }
            events.clear();
        }
        let stats = base_stats(champion, 1);
        println!("  {:<10} {:>5.0} health {:>3.0} armor: {} s, {shots} shots", CHAMPIONS[champion],
            stats.health, stats.armor, seconds.map_or("survived".to_string(), |s| format!("{s:.1}")));
    }
}

fn timeline(sample: u64, seats: u8, rush: bool) {
    // `CROWNFALL_SEED` replays a seed from a pacing run's hard stop lines.
    let seed = std::env::var("CROWNFALL_SEED").ok().and_then(|seed| seed.parse().ok())
        .unwrap_or_else(|| seeds_of(seed_set(), sample + 1)[sample as usize]);
    let contestants = roster(seats, seed);
    let mut game = new_match(&contestants, seed, rush);
    let mut events = Vec::new();
    let (mut minute, mut downs) = (0u32, [0u32; 2]);
    // `CROWNFALL_TIMELINE_STEP=15` adds a line that often with where the
    // pets and champions of each team are along the lane.
    let step = std::env::var("CROWNFALL_TIMELINE_STEP").ok()
        .and_then(|value| value.parse::<f32>().ok());
    let mut next_step = 0.0;
    let side = |team: &serde_json::Value| if team == 0 { "blue" } else { "red" };
    while game.placements().is_none() {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, TICK)))
            .collect::<Vec<_>>();
        game.step(&inputs, TICK, &mut events);
        let view = game.snapshot();
        let now = view["time"].as_f64().unwrap_or(0.0) as f32 - 45.0;
        for event in events.drain(..) {
            let at = clock(Some(now.max(0.0)));
            match event["kind"].as_str().unwrap_or("") {
                "crownfall_tower_down" => println!("{at} {} lost its {} tower{}{}",
                    side(&event["team"]),
                    ["outer", "inner", "last"][event["tier"].as_u64().unwrap_or(0) as usize],
                    event["lane"].as_u64().map_or(String::new(), |lane| format!(" in lane {lane}")),
                    if event["crumbled"] == true { " (crumbled)" } else { "" }),
                "crownfall_rift_open" => println!("{at} the Rift opens"),
                "crownfall_rift_result" => println!("{at} {} takes the Rift, Surge {:.0} s",
                    side(&event["team"]), event["surge"].as_f64().unwrap_or(0.0)),
                "crownfall_surge_over" => println!("{at} {}'s Surge ends", side(&event["team"])),
                "crownfall_camp_taken" => println!("{at} {} takes {}", side(&event["team"]),
                    event["camp_kind"].as_str().unwrap_or("")),
                "pet_arena_ko" => downs[event["team"].as_u64().unwrap_or(0) as usize] += 1,
                "crownfall_crown_fallen" => println!("{at} {}'s Crown breaks",
                    side(&event["team"])),
                _ => {}
            }
        }
        if let Some(step) = step.filter(|_| now >= next_step) {
            next_step += step;
            let xs = |rows: &serde_json::Value, team: u64| {
                let mut xs = rows.as_array().unwrap().iter()
                    .filter(|row| row["team"] == team && row["hp"].as_f64().unwrap_or(0.0) > 0.0
                        && row["respawn"].as_f64().unwrap_or(0.0) <= 0.0)
                    .filter_map(|row| row["pet_x"].as_f64().or(row["x"].as_f64()))
                    .map(|x| x.round() as i32).collect::<Vec<_>>();
                xs.sort();
                xs
            };
            println!("    {} champions {:?} | {:?} pets {:?} | {:?} towers {:?}", clock(Some(now)),
                xs(&view["players"], 0), xs(&view["players"], 1), xs(&view["minions"], 0),
                xs(&view["minions"], 1), view["towers"].as_array().unwrap().iter()
                    .map(|t| t["hp"].as_f64().unwrap_or(0.0).round() as i32).collect::<Vec<_>>());
        }
        if now >= 0.0 && (now / 60.0) as u32 > minute {
            minute = (now / 60.0) as u32;
            let players = view["players"].as_array().unwrap();
            let levels = |team: u64| players.iter().filter(|p| p["team"] == team)
                .map(|p| p["level"].as_u64().unwrap_or(0).to_string()).collect::<Vec<_>>().join("/");
            let gold = |team: u64| players.iter().filter(|p| p["team"] == team)
                .map(|p| p["earned"].as_u64().unwrap_or(0)).sum::<u64>();
            let towers = view["towers"].as_array().unwrap().iter()
                .map(|t| format!("{:.0}", t["hp"].as_f64().unwrap_or(0.0) / 100.0))
                .collect::<Vec<_>>().join(" ");
            println!("  {minute:>2}:00 takedowns {}-{} levels {} | {} gold {} | {} towers(x100) {} \
                crowns {:.0}/{:.0} rift {:.0}", downs[0], downs[1], levels(0), levels(1), gold(0),
                gold(1), towers, view["crown_hp"][0].as_f64().unwrap_or(0.0),
                view["crown_hp"][1].as_f64().unwrap_or(0.0),
                view["rift"]["marker"].as_f64().unwrap_or(0.0));
        }
    }
    let report = game.report();
    println!("ended {} winner {:?}", clock(Some(report.seconds)), report.winner);
}

/// The numbers this binary was built with, so a saved report says which
/// rules made it whatever the file is called.
fn rules_stamp() -> String {
    use party::pet_arena::{HEARTOAK_CORE, NIGHT_EDGE, PIERCE_SHARE, SECOND_BREATH_SHARE,
        STAR_CORE, ability_spec};
    format!("rules: pierce {PIERCE_SHARE}, Second Breath {SECOND_BREATH_SHARE}, Heartoak Core \
        {:.0} health, Night Edge {:.0} Attack, Star Core {:.0} Spell, Barkskin {:.0} + {} of health",
        ITEMS[HEARTOAK_CORE].stats.health, ITEMS[NIGHT_EDGE].stats.attack,
        ITEMS[STAR_CORE].stats.spell, ability_spec(3, 1).shield[0],
        ability_spec(3, 1).shield_health_share)
}

const WALK_SPEED: f32 = 4.8;

fn walks() {
    let towers = clash_tower_sites();
    let mut structures = towers.iter().map(|&(x, z)| (x, z, TOWER_FOOTPRINT)).collect::<Vec<_>>();
    structures.extend(CROWN_POS.map(|(x, z)| (x, z, CROWN_FOOTPRINT)));
    let paths = CrownfallPaths::new(false, &structures);
    let wall_area = JUNGLE_WALLS.iter().map(|(x0, x1, z0, z1)| (x1 - x0) * (z1 - z0)).sum::<f32>();
    let pond_depth = JUNGLE_WALLS[..BOARD_WALLS].iter().map(|wall| wall.2.abs().min(wall.3.abs()))
        .fold(0.0, f32::max);
    println!("Clash map: radius {ARENA_RADIUS}, area {:.0}; lanes at z {} and {}; {} wall blocks \
        covering {wall_area:.0}; boards round the pond from |z| {pond_depth}",
        std::f32::consts::PI * ARENA_RADIUS * ARENA_RADIUS, LANE_Z[0], LANE_Z[1],
        JUNGLE_WALLS.len());
    println!("towers (blue): {:?}", towers.iter().filter(|site| site.0 < 0.0).collect::<Vec<_>>());
    let lane = |lane: usize, x: f32| (x, lane_path_z(lane, x));
    let outer = |lane: usize| *towers.iter().filter(|site| site.0 < 0.0
        && site.1.signum() == LANE_Z[lane].signum() && site.1 != 0.0)
        .max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let hut = (HUT_POS[0].0 + 2.0, 0.0);
    let camp = SNOWLING_CAMPS.iter().copied().find(|at| at.0 < 0.0 && at.1 < 0.0).unwrap();
    let far_camp = SNOWLING_CAMPS.iter().copied().find(|at| at.0 > 0.0 && at.1 < 0.0).unwrap();
    let low_camp = SNOWLING_CAMPS.iter().copied().find(|at| at.0 < 0.0 && at.1 > 0.0).unwrap();
    let pond_pile = BRUSH.iter().copied().filter(|pile| pile.0 < 0.0 && pile.1 < 0.0)
        .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap();
    let rift_edge = |toward: (f32, f32)| {
        let reach = toward.0.hypot(toward.1);
        (toward.0 / reach * (RIFT_RADIUS - 1.0), toward.1 / reach * (RIFT_RADIUS - 1.0))
    };
    let stand_off = |from: (f32, f32), at: (f32, f32)| {
        let (dx, dz) = (from.0 - at.0, from.1 - at.1);
        let reach = dx.hypot(dz);
        (at.0 + dx / reach * 2.0, at.1 + dz / reach * 2.0)
    };
    let front = |tower: (f32, f32)| (tower.0 + 3.0, lane_path_z(if tower.1 < 0.0 { 0 } else { 1 },
        tower.0 + 3.0));
    let rows: Vec<(&str, (f32, f32), (f32, f32))> = vec![
        ("top lane middle to bottom lane middle", lane(0, 0.0), lane(1, 0.0)),
        ("top outer tower front to bottom outer tower front", front(outer(0)), front(outer(1))),
        ("hut to top outer tower front", hut, front(outer(0))),
        ("hut to bottom outer tower front", hut, front(outer(1))),
        ("hut to top lane middle", hut, lane(0, 0.0)),
        ("hut to Rift edge", hut, rift_edge(hut)),
        ("hut to own top Snowling camp", hut, stand_off(hut, camp)),
        ("own top Snowling camp to own bottom camp", stand_off(low_camp, camp),
            stand_off(camp, low_camp)),
        ("own top Snowling camp to enemy top camp", stand_off(far_camp, camp),
            stand_off(camp, far_camp)),
        ("own top Snowling camp to Emberhorn", stand_off(BUFF_CAMPS[0], camp),
            stand_off(camp, BUFF_CAMPS[0])),
        ("Emberhorn to Tidecaller", stand_off(BUFF_CAMPS[1], BUFF_CAMPS[0]),
            stand_off(BUFF_CAMPS[0], BUFF_CAMPS[1])),
        ("Rift centre to top lane middle", (0.0, 0.0), lane(0, 0.0)),
        ("Rift centre to bottom lane middle", (0.0, 0.0), lane(1, 0.0)),
        ("Rift centre to top outer tower front", (0.0, 0.0), front(outer(0))),
        ("own top Snowling camp to top outer tower front (gank)", stand_off(front(outer(0)), camp),
            front(outer(0))),
        ("pond snow pile to top lane middle (gank)", pond_pile, lane(0, 0.0)),
        ("portal pad to Rift centre", PORTALS[0], (0.0, 0.0)),
        ("portal pad to top lane middle", PORTALS[0], lane(0, 0.0)),
        ("Emberhorn to top lane middle", stand_off(lane(0, 0.0), BUFF_CAMPS[0]), lane(0, 0.0)),
    ];
    println!("{:<58} {:>8} {:>8} {:>6}", "walk", "distance", "seconds", "turns");
    for (name, from, to) in rows {
        let route = paths.route(from, to);
        println!("{name:<58} {:>8.1} {:>8.1} {:>6}", route.length, route.length / WALK_SPEED,
            route.points().len() - 1);
    }
}

/// What one match's lanes looked like, sampled once a second.
#[derive(Default)]
struct LaneTally {
    /// Pets a wave brought, by kind (guard, lantern, plow), and the waves counted.
    spawned: [u32; 3],
    waves: u32,
    /// One team's living pets in one lane at a minute, a sample per team and lane.
    alive: BTreeMap<u32, Vec<f32>>,
    /// Centre to centre, the nearest pet of the same team and lane: marching, then fighting.
    ally_gap: [Vec<f32>; 2],
    /// Centre to centre, the nearest pet of either team in the same lane, while fighting.
    any_gap: Vec<f32>,
    /// Edge to edge (centre distance less both radii), the nearest ally pet: marching, fighting.
    ally_clear: [Vec<f32>; 2],
}
fn kind_index(kind: PetKind) -> usize {
    match kind { PetKind::Guard => 0, PetKind::Lantern => 1, _ => 2 }
}
fn census(game: &PetArena, pets: &[LanePet], lanes: &std::collections::BTreeSet<usize>,
    tally: &mut LaneTally) {
    for pet in pets {
        let near = |same_team: bool| pets.iter()
            .filter(|other| other.id != pet.id && other.lane == pet.lane
                && (!same_team || other.team == pet.team))
            .map(|other| (pet.x - other.x).hypot(pet.z - other.z)).reduce(f32::min);
        if let Some(gap) = near(true) { tally.ally_gap[usize::from(!pet.marching)].push(gap); }
        let clear = pets.iter().filter(|other| other.id != pet.id && other.lane == pet.lane
                && other.team == pet.team)
            .map(|other| (pet.x - other.x).hypot(pet.z - other.z) - pet.kind.stats().radius
                - other.kind.stats().radius).reduce(f32::min);
        if let Some(clear) = clear { tally.ally_clear[usize::from(!pet.marching)].push(clear); }
        if !pet.marching { if let Some(gap) = near(false) { tally.any_gap.push(gap); } }
    }
    let minute = (game.match_seconds() / 60.0).round() as u32;
    if (game.match_seconds() - minute as f32 * 60.0).abs() < 0.5 * TICK {
        for &lane in lanes {
            for team in 0..2u8 {
                tally.alive.entry(minute).or_default().push(pets.iter()
                    .filter(|pet| pet.lane == lane && pet.team == team).count() as f32);
            }
        }
    }
}
fn lane_match(seats: u8, seed: u64, rush: bool) -> (LaneTally, MatchReport) {
    let contestants = roster(seats, seed);
    let mut game = new_match(&contestants, seed, rush);
    let mut events = Vec::new();
    let mut tally = LaneTally::default();
    let mut seen = std::collections::BTreeSet::new();
    let mut lanes = std::collections::BTreeSet::new();
    let mut next_census = 0.0;
    while game.placements().is_none() {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, TICK)))
            .collect::<Vec<_>>();
        game.step(&inputs, TICK, &mut events);
        let waves = events.iter().filter(|event| event["kind"] == "pet_minion_wave").count();
        events.clear();
        let pets = game.lane_pets();
        if waves > 0 {
            let lanes = pets.iter().map(|pet| (pet.lane, pet.team))
                .collect::<std::collections::BTreeSet<_>>();
            tally.waves += lanes.len() as u32;
        }
        for pet in &pets {
            lanes.insert(pet.lane);
            if seen.insert(pet.id) { tally.spawned[kind_index(pet.kind)] += 1; }
        }
        let seconds = game.match_seconds();
        let on_minute = seconds > 0.0
            && (seconds - (seconds / 60.0).round() * 60.0).abs() < 0.5 * TICK;
        if seconds >= next_census || on_minute {
            if seconds >= next_census { next_census = seconds.floor() + 1.0; }
            census(&game, &pets, &lanes, &mut tally);
        }
    }
    (tally, game.report())
}
fn lanes(seats: u8, samples: u64, threads: usize, rush: bool) {
    let set = seed_set();
    let seeds = seeds_of(set, samples);
    let mut runs = Vec::new();
    std::thread::scope(|scope| {
        let handles = (0..threads).map(|thread| {
            let seeds = &seeds;
            scope.spawn(move || seeds.iter().skip(thread).step_by(threads)
                .map(|seed| lane_match(seats, *seed, rush)).collect::<Vec<_>>())
        }).collect::<Vec<_>>();
        for handle in handles { runs.extend(handle.join().unwrap()); }
    });
    let label = if rush { "Rush".to_string() } else { format!("Clash {seats} seats") };
    println!("{label}, seed set {set}: lane pets over {} matches (radius guard {}, lantern {}, \
        plow {})", runs.len(), PetKind::Guard.stats().radius, PetKind::Lantern.stats().radius,
        PetKind::Plow.stats().radius);
    let spawned = runs.iter().fold([0u32; 3], |sum, (tally, _)|
        [0, 1, 2].map(|kind| sum[kind] + tally.spawned[kind]));
    let waves = runs.iter().map(|(tally, _)| tally.waves).sum::<u32>().max(1) as f32;
    println!("  a wave brings {:.2} guards, {:.2} lanterns, {:.2} plows: {:.2} pets",
        spawned[0] as f32 / waves, spawned[1] as f32 / waves, spawned[2] as f32 / waves,
        spawned.iter().sum::<u32>() as f32 / waves);
    let mut alive = BTreeMap::<u32, Vec<f32>>::new();
    for (tally, _) in &runs {
        for (minute, counts) in &tally.alive { alive.entry(*minute).or_default().extend(counts); }
    }
    for minute in [2u32, 4, 6, 8, 15] {
        let Some(counts) = alive.get_mut(&minute) else { continue };
        let max = counts.iter().copied().fold(0.0, f32::max);
        println!("  one team's pets alive in a lane at {minute}:00: mean {:.1}, median {:.0}, \
            most {max:.0} ({} samples)", mean(counts).unwrap_or(0.0),
            median(counts).unwrap_or(0.0), counts.len());
    }
    let spread = |name: &str, mut gaps: Vec<f32>| {
        gaps.sort_by(f32::total_cmp);
        let at = |share: f32| gaps.get(((gaps.len().max(1) - 1) as f32 * share) as usize)
            .copied().unwrap_or(0.0);
        let under = |limit: f32| 100.0 * gaps.iter().filter(|gap| **gap < limit).count() as f32
            / gaps.len().max(1) as f32;
        println!("  {name}: 10th percentile {:.2}, median {:.2}, 90th {:.2}; under 1.0 apart {:.0}%, \
            under 1.5 {:.0}%, under 2.0 {:.0}% ({} samples)", at(0.1), at(0.5), at(0.9),
            under(1.0), under(1.5), under(2.0), gaps.len());
    };
    let gather = |pick: fn(&LaneTally) -> &Vec<f32>| runs.iter()
        .flat_map(|(tally, _)| pick(tally).iter().copied()).collect::<Vec<_>>();
    spread("nearest ally pet, marching", gather(|tally| &tally.ally_gap[0]));
    spread("nearest ally pet, fighting", gather(|tally| &tally.ally_gap[1]));
    spread("nearest pet of either team, fighting", gather(|tally| &tally.any_gap));
    for (name, fighting) in [("marching", 0usize), ("fighting", 1)] {
        let clear = runs.iter().flat_map(|(tally, _)| tally.ally_clear[fighting].iter().copied())
            .collect::<Vec<_>>();
        let touching = clear.iter().filter(|gap| **gap < -0.05).count();
        println!("  edge to edge with the nearest ally, {name}: median {:.2}; bodies overlap in \
            {:.0}% of samples", median(&mut clear.clone()).unwrap_or(0.0),
            100.0 * touching as f32 / clear.len().max(1) as f32);
    }
    let reports = runs.iter().map(|(_, report)| report).collect::<Vec<_>>();
    let mut lengths = reports.iter().map(|report| report.seconds).collect::<Vec<_>>();
    println!("  length mean {} median {}", clock(mean(&lengths)), clock(median(&mut lengths)));
    economy(&reports);
}

fn main() {
    println!("{}", rules_stamp());
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let number = |at: usize, default: u64| args.get(at).and_then(|value| value.parse().ok())
        .unwrap_or(default);
    let has = |word: &str| args.iter().any(|arg| arg == word) || word == "rush" && duel_format();
    DUEL.store(args.iter().skip(1).any(|arg| arg == "duel"), Ordering::Relaxed);
    YULE.store(args.iter().skip(1).any(|arg| arg == "yule"), Ordering::Relaxed);
    match args.first().map(String::as_str) {
        Some("duel") => duels(has("items")),
        Some("robin") => round_robin(number(1, 50) as usize, number(2, 6) as usize),
        Some("tower") => towers(),
        Some("stamp") => {}
        Some("casts") => casts(),
        Some("noise") => noise(number(1, 8) as u8, number(2, 400), number(3, 6) as usize,
            number(4, 5), has("rush")),
        Some("survival") => survival(),
        Some("progression") => progression(),
        Some("fight") => {
            let side = |at: usize| {
                let champion = CHAMPIONS.iter().position(|name| args.get(at)
                    .is_some_and(|arg| name.eq_ignore_ascii_case(arg))).expect("a champion's name");
                let level = number(at + 1, 18) as u8;
                let items = if args.get(at + 2).is_some_and(|arg| arg == "two") { two_items(champion) }
                    else { held_at(champion, level) };
                (champion, level, items)
            };
            let first = side(1);
            let second = side(if args.get(3).is_some_and(|arg| arg == "two") { 4 } else { 3 });
            fight_breakdown(first, second);
        }
        Some("shield") => shields(),
        Some("burst") => bursts(args.get(1).and_then(|value| value.parse().ok()).unwrap_or(4.0),
            args.get(2).and_then(|value| value.parse().ok())),
        Some("versus") => versus(number(1, 0) as usize, number(2, 50) as usize),
        Some("timeline") => timeline(number(1, 0), number(2, 8) as u8, has("rush")),
        Some("walks") => walks(),
        Some("lanes") => lanes(number(1, 8) as u8, number(2, 48), number(3, 6) as usize,
            has("rush")),
        Some("pacing") | None => pacing(number(1, 8) as u8, number(2, 48), number(3, 6) as usize,
            has("rush")),
        // A mistyped report used to run the pacing report in its place and look like an answer.
        Some(other) => {
            eprintln!("crownfall_report: no report called {other}");
            std::process::exit(2);
        }
    }
}
