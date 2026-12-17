//! Full-Match 5v5 Snowdrift Summit Balance Simulator across all 50 Crownfall champions.
//!
//! Usage:
//!   cargo run --release -p party --example summit_5v5_balance -- [num_games] [dt_hz] [ai_stride] [seed_base] [out_csv]
//!
//! Runs full 10-bot 5v5 Snowdrift Summit (`MapKind::Summit`) matches in parallel across all
//! available CPU cores with balanced non-mirror drafts across `[Top, Carry, Support, Roamer, Mid]`,
//! equalizing champion exposure & Blue/Red side assignment, and prints per-champion, per-class,
//! per-role, and side win-rate diagnostics.

use party::bout::{Bout, Contestant, Input};
use party::pet_arena::{
    CHAMPIONS, CHAMPION_STATS, PetArena, champion_allowed,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const NUM_CHAMPS: usize = 50;

#[derive(Default, Clone)]
struct ChampAcc {
    games: u32,
    wins: u32,
    blue_games: u32,
    blue_wins: u32,
    kills: u64,
    deaths: u64,
    assists: u64,
    damage: f64,
    taken: f64,
    structures: f64,
    mended: f64,
    gold: u64,
    level_sum: u64,
    seconds_sum: f64,
}

impl ChampAcc {
    fn add(&mut self, o: &ChampAcc) {
        self.games += o.games;
        self.wins += o.wins;
        self.blue_games += o.blue_games;
        self.blue_wins += o.blue_wins;
        self.kills += o.kills;
        self.deaths += o.deaths;
        self.assists += o.assists;
        self.damage += o.damage;
        self.taken += o.taken;
        self.structures += o.structures;
        self.mended += o.mended;
        self.gold += o.gold;
        self.level_sum += o.level_sum;
        self.seconds_sum += o.seconds_sum;
    }
    fn wr(&self) -> f64 {
        if self.games == 0 {
            50.0
        } else {
            100.0 * f64::from(self.wins) / f64::from(self.games)
        }
    }
    fn blue_wr(&self) -> f64 {
        if self.blue_games == 0 {
            50.0
        } else {
            100.0 * f64::from(self.blue_wins) / f64::from(self.blue_games)
        }
    }
    fn red_wr(&self) -> f64 {
        let rg = self.games.saturating_sub(self.blue_games);
        let rw = self.wins.saturating_sub(self.blue_wins);
        if rg == 0 {
            50.0
        } else {
            100.0 * f64::from(rw) / f64::from(rg)
        }
    }
}

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        let mut r = Self(seed ^ 0x9E37_79B9_7F4A_7C15);
        r.next();
        r
    }
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 ^ (self.0 >> 32)
    }
    fn idx(&mut self, n: usize) -> usize {
        (self.next() as usize) % n
    }
}

/// Build the 5 Summit role pools (`[Top=0, Carry=1, Support=2, Roamer=3, Mid=4]`) using `champion_allowed`.
fn role_pools() -> [Vec<usize>; 5] {
    let mut pools: [Vec<usize>; 5] = Default::default();
    for pos in 0..5 {
        for champ in 0..NUM_CHAMPS {
            if champion_allowed(pos, champ) {
                pools[pos].push(champ);
            }
        }
    }
    pools
}

/// Draft two role-balanced 5v5 teams with ZERO mirror champions and ZERO same-team duplicates,
/// guaranteeing every champion gets uniform sample coverage and 50/50 Blue/Red splits.
fn draft_5v5(
    rng: &mut Rng,
    pools: &[Vec<usize>; 5],
    forced_champ: usize,
    forced_team: u8,
) -> ([usize; 5], [usize; 5]) {
    let mut eligible: Vec<usize> = (0..5)
        .filter(|&pos| pools[pos].contains(&forced_champ))
        .collect();
    if eligible.is_empty() {
        eligible.push(4);
    }
    let forced_pos = eligible[rng.idx(eligible.len())];

    let mut used = [false; 64];
    used[forced_champ] = true;
    let mut blue = [0usize; 5];
    let mut red = [0usize; 5];

    if forced_team == 0 {
        blue[forced_pos] = forced_champ;
    } else {
        red[forced_pos] = forced_champ;
    }

    for pos in 0..5 {
        for team in 0..2u8 {
            if team == forced_team && pos == forced_pos {
                continue;
            }
            let pool = &pools[pos];
            let mut chosen = None;
            for _ in 0..48 {
                let c = pool[rng.idx(pool.len())];
                if !used[c] {
                    chosen = Some(c);
                    break;
                }
            }
            let c = chosen.unwrap_or_else(|| (0..NUM_CHAMPS).find(|&c| !used[c]).unwrap_or(0));
            used[c] = true;
            if team == 0 {
                blue[pos] = c;
            } else {
                red[pos] = c;
            }
        }
    }
    (blue, red)
}

#[derive(Default)]
struct WorkerAcc {
    champs: Vec<ChampAcc>,
    roles: [ChampAcc; 5],
    games: u32,
    blue_wins: u32,
    red_wins: u32,
    timeouts: u32,
    draws: u32,
    durations: Vec<f32>,
    tower_deaths: u64,
    total_kills: u64,
}

impl WorkerAcc {
    fn new() -> Self {
        Self {
            champs: vec![ChampAcc::default(); NUM_CHAMPS],
            ..Default::default()
        }
    }
    fn merge(&mut self, o: WorkerAcc) {
        for i in 0..NUM_CHAMPS {
            self.champs[i].add(&o.champs[i]);
        }
        for r in 0..5 {
            self.roles[r].add(&o.roles[r]);
        }
        self.games += o.games;
        self.blue_wins += o.blue_wins;
        self.red_wins += o.red_wins;
        self.timeouts += o.timeouts;
        self.draws += o.draws;
        self.durations.extend(o.durations);
        self.tower_deaths += o.tower_deaths;
        self.total_kills += o.total_kills;
    }
}

fn simulate_match(
    game_idx: usize,
    seed: u64,
    dt: f32,
    ai_stride: usize,
    pools: &[Vec<usize>; 5],
    acc: &mut WorkerAcc,
) {
    let mut rng = Rng::new(seed);
    let forced_champ = game_idx % NUM_CHAMPS;
    let forced_team = ((game_idx / NUM_CHAMPS) % 2) as u8;
    let (blue, red) = draft_5v5(&mut rng, pools, forced_champ, forced_team);

    let contestants: Vec<Contestant> = (0..10u8)
        .map(|seat| Contestant::bot(seat, 0.85).on_team(seat / 5))
        .collect();
    let mut game = PetArena::new_summit(&contestants, seed);
    game.without_party_contests();
    game.set_team_lineups(&blue, &red);
    game.skip_draft();

    let mut events = Vec::with_capacity(64);
    let mut inputs: Vec<(u8, Input)> = (0..10u8).map(|s| (s, Input::default())).collect();
    let ai_dt = dt * ai_stride as f32;
    let mut tick: usize = 0;

    while game.placements().is_none() {
        if tick % ai_stride == 0 {
            for seat in 0..10u8 {
                inputs[usize::from(seat)].1 = game.bot_input(seat, ai_dt);
            }
        } else {
            // Clear one-shot button edges on intermediate physics sub-ticks while holding stick/target.
            for (_, inp) in &mut inputs {
                inp.press = None;
                inp.jump = false;
                inp.crouch = false;
                inp.fire = false;
            }
        }
        game.step(&inputs, dt, &mut events);
        events.clear();
        tick += 1;
        // Safety cap (60 game minutes — zero artificial draws!)
        if tick as f32 * dt > 3600.0 {
            break;
        }
    }

    let report = game.report();
    acc.games += 1;
    acc.durations.push(report.seconds);
    acc.tower_deaths += report.tower_kills.len() as u64;
    if report.timed_out {
        acc.timeouts += 1;
    }

    // Decide winner: crown winner, or crown HP tiebreak if timed out without clear winner.
    let winner = report.winner.or_else(|| {
        if (report.crown_hp[0] - report.crown_hp[1]).abs() > 1.0 {
            Some(if report.crown_hp[0] > report.crown_hp[1] { 0 } else { 1 })
        } else {
            None
        }
    });
    match winner {
        Some(0) => acc.blue_wins += 1,
        Some(1) => acc.red_wins += 1,
        _ => acc.draws += 1,
    }

    for c in &report.champions {
        let champ = c.champion % NUM_CHAMPS;
        let won = winner == Some(c.team);
        let is_blue = c.team == 0;
        let kills = c.takedowns.max(0) as u64;
        acc.total_kills += kills;

        let entry = ChampAcc {
            games: 1,
            wins: u32::from(won),
            blue_games: u32::from(is_blue),
            blue_wins: u32::from(is_blue && won),
            kills,
            deaths: u64::from(c.deaths),
            assists: u64::from(c.assists),
            damage: f64::from(c.tally[0]),
            taken: f64::from(c.tally[1]),
            structures: f64::from(c.tally[2]),
            mended: f64::from(c.mended),
            gold: u64::from(c.earned),
            level_sum: u64::from(c.level),
            seconds_sum: f64::from(report.seconds.max(60.0)),
        };
        acc.champs[champ].add(&entry);
        if let Some(pos) = c.position {
            if pos < 5 {
                acc.roles[pos].add(&entry);
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let num_games: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(10_000);
    let dt_hz: f32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(15.0);
    let ai_stride: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2).max(1);
    let seed_base: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let out_csv = args.get(4).cloned();

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(8)
        .min(num_games.max(1));
    let dt = 1.0 / dt_hz;
    let pools = role_pools();

    eprintln!(
        "=== 5v5 Snowdrift Summit Balance Sim: {num_games} games | {threads} threads | dt=1/{dt_hz:.0}s | ai_stride={ai_stride} | seed_base={seed_base} ==="
    );
    let started = Instant::now();
    let completed = AtomicUsize::new(0);
    let next_idx = AtomicUsize::new(0);

    let mut total = WorkerAcc::new();
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let pools = &pools;
                let completed = &completed;
                let next_idx = &next_idx;
                scope.spawn(move || {
                    let mut local = WorkerAcc::new();
                    loop {
                        let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                        if idx >= num_games {
                            break;
                        }
                        let seed = seed_base.wrapping_add(idx as u64 * 997 + 13);
                        simulate_match(idx, seed, dt, ai_stride, pools, &mut local);
                        let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                        let step = if num_games >= 1000 { 500 } else { (num_games / 4).max(1) };
                        if done % step == 0 || done == num_games {
                            let secs = started.elapsed().as_secs_f64().max(0.001);
                            let rate = done as f64 / secs;
                            let eta = (num_games - done) as f64 / rate.max(0.001);
                            eprintln!(
                                "  progress: {done}/{num_games} ({:.1}%) | {:.1}s elapsed | {:.1} games/s | ETA {:.0}s",
                                100.0 * done as f64 / num_games as f64,
                                secs,
                                rate,
                                eta
                            );
                        }
                    }
                    local
                })
            })
            .collect();
        for h in handles {
            total.merge(h.join().unwrap());
        }
    });

    let wall = started.elapsed().as_secs_f64();
    let mut durs = total.durations.clone();
    durs.sort_by(f32::total_cmp);
    let avg_dur = if durs.is_empty() {
        0.0
    } else {
        durs.iter().sum::<f32>() / durs.len() as f32
    };
    let med_dur = durs.get(durs.len() / 2).copied().unwrap_or(0.0);
    let decisive = (total.blue_wins + total.red_wins).max(1) as f64;

    println!("\n======================================================================");
    println!(
        "5v5 SNOWDRIFT SUMMIT BALANCE REPORT ({} games in {:.1}s = {:.1} games/s)",
        total.games,
        wall,
        f64::from(total.games) / wall.max(0.001)
    );
    println!(
        "Blue WR: {:.2}% ({}) | Red WR: {:.2}% ({}) | Draws: {} | Timeouts: {} ({:.1}%)",
        100.0 * f64::from(total.blue_wins) / decisive,
        total.blue_wins,
        100.0 * f64::from(total.red_wins) / decisive,
        total.red_wins,
        total.draws,
        total.timeouts,
        100.0 * f64::from(total.timeouts) / f64::from(total.games.max(1)),
    );
    println!(
        "Match Duration: avg {}:{:02} | median {}:{:02} | avg towers: {:.1} | avg kills: {:.1}",
        avg_dur as u32 / 60,
        avg_dur as u32 % 60,
        med_dur as u32 / 60,
        med_dur as u32 % 60,
        total.tower_deaths as f64 / f64::from(total.games.max(1)),
        total.total_kills as f64 / f64::from(total.games.max(1)),
    );
    println!("======================================================================");

    // Per-Class summary
    let mut by_class: BTreeMap<&'static str, ChampAcc> = BTreeMap::new();
    for (id, acc) in total.champs.iter().enumerate() {
        by_class
            .entry(CHAMPION_STATS[id].class.name())
            .or_default()
            .add(acc);
    }
    println!("\n--- CLASS SUMMARY ---");
    println!(
        "{:<12} {:>7} {:>7} {:>6} {:>6} {:>6} {:>7} {:>7} {:>7} {:>7} {:>6}",
        "Class", "Games", "WR%", "K", "D", "A", "Dmg/m", "Tkn/m", "Mnd/m", "Struct", "Gold"
    );
    for (cls, a) in &by_class {
        let g = f64::from(a.games.max(1));
        let mins = (a.seconds_sum / 60.0).max(1.0);
        println!(
            "{:<12} {:>7} {:>6.2}% {:>6.2} {:>6.2} {:>6.2} {:>7.0} {:>7.0} {:>7.0} {:>7.0} {:>6.0}",
            cls,
            a.games,
            a.wr(),
            a.kills as f64 / g,
            a.deaths as f64 / g,
            a.assists as f64 / g,
            a.damage / mins,
            a.taken / mins,
            a.mended / mins,
            a.structures / g,
            a.gold as f64 / g,
        );
    }

    // Per-Role summary
    let role_names = ["Top", "Carry", "Support", "Roamer", "Mid"];
    println!("\n--- ROLE SUMMARY ---");
    println!(
        "{:<10} {:>7} {:>6} {:>6} {:>6} {:>7} {:>7} {:>7} {:>7} {:>6} {:>5}",
        "Role", "Games", "K", "D", "A", "Dmg/m", "Tkn/m", "Mnd/m", "Struct", "Gold", "Lvl"
    );
    for (r, name) in role_names.iter().enumerate() {
        let a = &total.roles[r];
        let g = f64::from(a.games.max(1));
        let mins = (a.seconds_sum / 60.0).max(1.0);
        println!(
            "{:<10} {:>7} {:>6.2} {:>6.2} {:>6.2} {:>7.0} {:>7.0} {:>7.0} {:>7.0} {:>6.0} {:>5.1}",
            name,
            a.games,
            a.kills as f64 / g,
            a.deaths as f64 / g,
            a.assists as f64 / g,
            a.damage / mins,
            a.taken / mins,
            a.mended / mins,
            a.structures / g,
            a.gold as f64 / g,
            a.level_sum as f64 / g,
        );
    }

    // Per-Champion table sorted by WR% descending
    let mut order: Vec<usize> = (0..NUM_CHAMPS).collect();
    order.sort_by(|&a, &b| total.champs[b].wr().total_cmp(&total.champs[a].wr()));

    println!("\n--- ALL 50 CHAMPIONS (SORTED BY WIN RATE) ---");
    println!(
        "{:>2} {:<15} {:<10} {:>5} {:>6} {:>6} {:>6} {:>5} {:>5} {:>5} {:>6} {:>6} {:>6} {:>6} {:>5} {:>4}",
        "ID", "Champion", "Class", "Games", "WR%", "Blu%", "Red%", "K", "D", "A", "Dmg/m", "Tkn/m", "Mnd/m", "Strct", "Gold", "Lvl"
    );
    let mut wrs = Vec::with_capacity(NUM_CHAMPS);
    let mut severe_hi = Vec::new();
    let mut severe_lo = Vec::new();
    let mut mod_hi = Vec::new();
    let mut mod_lo = Vec::new();

    for &id in &order {
        let a = &total.champs[id];
        let wr = a.wr();
        wrs.push(wr);
        if wr >= 55.0 {
            severe_hi.push((id, wr));
        } else if wr >= 53.5 {
            mod_hi.push((id, wr));
        } else if wr <= 45.0 {
            severe_lo.push((id, wr));
        } else if wr <= 46.5 {
            mod_lo.push((id, wr));
        }
        let g = f64::from(a.games.max(1));
        let mins = (a.seconds_sum / 60.0).max(1.0);
        let flag = if wr >= 55.0 {
            " <<OP"
        } else if wr <= 45.0 {
            " <<UP"
        } else if wr >= 53.5 {
            " <hi"
        } else if wr <= 46.5 {
            " <lo"
        } else {
            ""
        };
        println!(
            "{:>2} {:<15} {:<10} {:>5} {:>5.2}% {:>5.1}% {:>5.1}% {:>5.2} {:>5.2} {:>5.2} {:>6.0} {:>6.0} {:>6.0} {:>6.0} {:>5.0} {:>4.1}{}",
            id,
            CHAMPIONS[id],
            CHAMPION_STATS[id].class.name(),
            a.games,
            wr,
            a.blue_wr(),
            a.red_wr(),
            a.kills as f64 / g,
            a.deaths as f64 / g,
            a.assists as f64 / g,
            a.damage / mins,
            a.taken / mins,
            a.mended / mins,
            a.structures / g,
            a.gold as f64 / g,
            a.level_sum as f64 / g,
            flag
        );
    }

    let mean_wr = wrs.iter().sum::<f64>() / wrs.len() as f64;
    let var = wrs.iter().map(|w| (w - mean_wr).powi(2)).sum::<f64>() / wrs.len() as f64;
    let std_wr = var.sqrt();
    let max_wr = wrs.first().copied().unwrap_or(50.0);
    let min_wr = wrs.last().copied().unwrap_or(50.0);
    println!("\n--- DISTRIBUTION & OUTLIERS ---");
    println!(
        "Min WR: {:.2}% | Max WR: {:.2}% | Spread: {:.2}pp | StdDev: {:.2}pp",
        min_wr,
        max_wr,
        max_wr - min_wr,
        std_wr
    );
    println!(
        "Severe outliers (>=55% or <=45%): {} high, {} low",
        severe_hi.len(),
        severe_lo.len()
    );
    println!(
        "Moderate outliers (53.5-55% or 45-46.5%): {} high, {} low",
        mod_hi.len(),
        mod_lo.len()
    );

    if let Some(csv_path) = out_csv {
        let mut out = String::from(
            "id,name,class,games,wins,wr,blue_wr,red_wr,kills,deaths,assists,dmg_per_min,taken_per_min,mended_per_min,structures,gold,level\n",
        );
        for id in 0..NUM_CHAMPS {
            let a = &total.champs[id];
            let g = f64::from(a.games.max(1));
            let mins = (a.seconds_sum / 60.0).max(1.0);
            out.push_str(&format!(
                "{},{},{},{},{},{:.4},{:.4},{:.4},{:.3},{:.3},{:.3},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2}\n",
                id,
                CHAMPIONS[id],
                CHAMPION_STATS[id].class.name(),
                a.games,
                a.wins,
                a.wr(),
                a.blue_wr(),
                a.red_wr(),
                a.kills as f64 / g,
                a.deaths as f64 / g,
                a.assists as f64 / g,
                a.damage / mins,
                a.taken / mins,
                a.mended / mins,
                a.structures / g,
                a.gold as f64 / g,
                a.level_sum as f64 / g,
            ));
        }
        if let Err(e) = std::fs::write(&csv_path, out) {
            eprintln!("Failed to write CSV to {csv_path}: {e}");
        } else {
            eprintln!("Wrote CSV -> {csv_path}");
        }
    }
}
