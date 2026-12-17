//! Multi-level 5v5 Teamfight Balance Benchmark across all 50 Crownfall champions.
//!
//! Usage:
//!   cargo run --release -p party --example teamfight_balance -- [fights_per_level]
//!
//! Runs realistic role-balanced 5v5 teamfights (Top / Roamer / Mid / Carry / Support)
//! at 4 power-spike levels:
//!   - Level  3 (early skirmish, starter item, no ultimates)
//!   - Level  6 (first ultimate spike, boots + 1 core item)
//!   - Level 11 (mid-game objective fight, boots + 3 core items)
//!   - Level 16 (late-game full-build teamfight, boots + 5 core items)
//!
//! Reports per-champion win rates at every level + overall, damage dealt, damage taken,
//! healing/shielding (`mended`), KDA, survival rate, class-level balance, and outliers.

use party::bout::Bout;
use party::pet_arena::{
    CHAMPIONS, CHAMPION_STATS, Class, PetArena, StagedFighter, champion_allowed, class_of,
    recommended_build,
};
use std::collections::BTreeMap;

const LEVELS: [u8; 4] = [3, 6, 11, 16];
const TICK: f32 = 1.0 / 30.0;
const MAX_FIGHT_SECONDS: f32 = 32.0;

#[derive(Default, Clone)]
struct ChampAcc {
    fights: u32,
    wins: u32,
    survived: u32,
    kills: u32,
    deaths: u32,
    assists: u32,
    damage: f64,
    taken: f64,
    mended: f64,
}

impl ChampAcc {
    fn add(&mut self, o: &ChampAcc) {
        self.fights += o.fights;
        self.wins += o.wins;
        self.survived += o.survived;
        self.kills += o.kills;
        self.deaths += o.deaths;
        self.assists += o.assists;
        self.damage += o.damage;
        self.taken += o.taken;
        self.mended += o.mended;
    }
    fn wr(&self) -> f64 {
        if self.fights == 0 {
            50.0
        } else {
            100.0 * f64::from(self.wins) / f64::from(self.fights)
        }
    }
}

struct Rng(u64);
impl Rng {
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

fn items_for_level(champion: usize, position: usize, level: u8) -> Vec<usize> {
    let build = recommended_build(champion, Some(position));
    match level {
        1..=4 => vec![build.start],
        5..=8 => vec![build.boots, build.core[0]],
        9..=13 => vec![build.boots, build.core[0], build.core[1], build.core[2]],
        _ => vec![
            build.boots,
            build.core[0],
            build.core[1],
            build.core[2],
            build.core[3],
            build.core[4],
        ],
    }
}

/// Build the 5 role pools (`[Top=0, Carry=1, Support=2, Roamer=3, Mid=4]`) using `champion_allowed`.
fn role_pools() -> [Vec<usize>; 5] {
    let mut pools: [Vec<usize>; 5] = Default::default();
    for pos in 0..5 {
        for champ in 0..CHAMPIONS.len() {
            if champion_allowed(pos, champ) {
                pools[pos].push(champ);
            }
        }
    }
    pools
}

/// Front-to-back formation positions for team 0 (`-X`) and team 1 (`+X`) by role slot:
/// slot 0=Top (frontline), 3=Roamer (flank/dive), 4=Mid (midline), 1=Carry (backline), 2=Support (backline).
fn formation_pos(team: u8, role_slot: usize, class: Class) -> (f32, f32) {
    let sign = if team == 0 { -1.0_f32 } else { 1.0_f32 };
    let (depth, lateral) = match (role_slot, class) {
        (0, _) => (4.6, -2.4),
        (3, Class::Frontline | Class::Skirmisher) => (4.8, 2.4),
        (3, _) => (6.6, 4.0),
        (4, Class::Assassin | Class::Skirmisher | Class::Frontline) => (6.2, -0.4),
        (4, _) => (8.8, -2.2),
        (1, _) => (10.2, 1.4),
        _ => (9.6, 3.6),
    };
    (sign * depth, if team == 0 { lateral } else { -lateral })
}

/// Draft two balanced 5v5 teams with ZERO mirror champions and ZERO same-team duplicates,
/// biasing the featured champion `forced_champ` into team 0 (or team 1 on odd fights)
/// so ALL 50 champions get uniform high-precision sample counts!
fn draft_balanced_5v5(
    rng: &mut Rng,
    pools: &[Vec<usize>; 5],
    forced_champ: usize,
    forced_team: u8,
) -> [(usize, usize); 10] {
    // Find eligible positions for forced_champ.
    let mut eligible: Vec<usize> = (0..5)
        .filter(|&pos| pools[pos].contains(&forced_champ))
        .collect();
    if eligible.is_empty() {
        eligible.push(4);
    }
    let forced_pos = eligible[rng.idx(eligible.len())];

    let mut used = [false; 64];
    used[forced_champ] = true;
    let mut picks = [(0usize, 0usize); 10]; // (champ, pos)

    let seat_of = |team: u8, pos: usize| usize::from(team) * 5 + pos;
    picks[seat_of(forced_team, forced_pos)] = (forced_champ, forced_pos);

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
            let c = chosen.unwrap_or_else(|| {
                (0..CHAMPIONS.len()).find(|&c| !used[c]).unwrap_or(0)
            });
            used[c] = true;
            picks[seat_of(team, pos)] = (c, pos);
        }
    }
    picks
}

fn simulate_5v5(
    picks: &[(usize, usize); 10],
    level: u8,
    seed: u64,
) -> (u8, f32, [ChampAcc; 10]) {
    let ultimates = level >= 6;
    let mut fighters = Vec::with_capacity(10);
    for seat in 0..10usize {
        let team = (seat / 5) as u8;
        let (champ, pos) = picks[seat];
        let class = CHAMPION_STATS[champ].class;
        fighters.push(StagedFighter {
            champion: champ,
            level,
            items: items_for_level(champ, pos, level),
            team,
            at: formation_pos(team, pos, class),
        });
    }
    let mut game = PetArena::new_teamfight_stage(&fighters, ultimates, seed);
    let mut events = Vec::new();
    let mut elapsed = 0.0_f32;
    let max_ticks = (MAX_FIGHT_SECONDS / TICK) as usize;

    for _ in 0..max_ticks {
        let inputs: Vec<(u8, _)> = (0..10u8)
            .map(|seat| (seat, game.teamfight_input(seat, ultimates)))
            .collect();
        game.step(&inputs, TICK, &mut events);
        events.clear();
        elapsed += TICK;

        let alive0 = (0..5u8)
            .filter(|&s| game.staged_stats(s).is_some_and(|(_, hp)| hp > 0.0))
            .count();
        let alive1 = (5..10u8)
            .filter(|&s| game.staged_stats(s).is_some_and(|(_, hp)| hp > 0.0))
            .count();
        if alive0 == 0 || alive1 == 0 {
            break;
        }
    }

    let report = game.report();
    let mut alive = [0usize; 2];
    let mut hp_share = [0.0_f32; 2];
    for c in &report.champions {
        let t = usize::from(c.team);
        if c.deaths == 0 && c.health.0 > 0.0 {
            alive[t] += 1;
            hp_share[t] += c.health.0 / c.health.1.max(1.0);
        }
    }
    let winner = if alive[0] != alive[1] {
        if alive[0] > alive[1] { 0 } else { 1 }
    } else if hp_share[0] >= hp_share[1] {
        0
    } else {
        1
    };

    let mut per_seat: [ChampAcc; 10] = Default::default();
    for (i, c) in report.champions.iter().enumerate() {
        per_seat[i] = ChampAcc {
            fights: 1,
            wins: u32::from(c.team == winner),
            survived: u32::from(c.deaths == 0 && c.health.0 > 0.0),
            kills: c.takedowns.max(0) as u32,
            deaths: u32::from(c.deaths),
            assists: u32::from(c.assists),
            damage: f64::from(c.tally[0]),
            taken: f64::from(c.tally[1]),
            mended: f64::from(c.mended),
        };
    }
    (winner, elapsed, per_seat)
}

fn main() {
    let fights_per_level: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(500);
    let n_champs = CHAMPIONS.len();
    let pools = role_pools();
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(12);

    println!(
        "=== Crownfall 5v5 Multi-Level Teamfight Balance Benchmark ===\n\
         Champions: {n_champs} | Levels: {:?} | Fights/level: {fights_per_level} ({} total 5v5s) | Threads: {threads}\n",
        LEVELS,
        fights_per_level * LEVELS.len()
    );

    let mut by_level: Vec<Vec<ChampAcc>> = vec![vec![ChampAcc::default(); n_champs]; LEVELS.len()];
    let mut avg_duration = [0.0_f64; 4];

    for (li, &level) in LEVELS.iter().enumerate() {
        let chunk = fights_per_level.div_ceil(threads);
        let mut merged = vec![ChampAcc::default(); n_champs];
        let mut dur_sum = 0.0_f64;

        std::thread::scope(|s| {
            let mut handles = Vec::new();
            for tid in 0..threads {
                let start = tid * chunk;
                let end = (start + chunk).min(fights_per_level);
                if start >= end {
                    continue;
                }
                let pools_ref = &pools;
                handles.push(s.spawn(move || {
                    let mut local = vec![ChampAcc::default(); n_champs];
                    let mut local_dur = 0.0_f64;
                    for f in start..end {
                        let seed = ((li as u64 + 1) << 40) ^ (f as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ 0xCAFE_BABE;
                        let mut rng = Rng(seed);
                        let forced_champ = f % n_champs;
                        let forced_team = ((f / n_champs) % 2) as u8;
                        let picks = draft_balanced_5v5(&mut rng, pools_ref, forced_champ, forced_team);
                        let (_winner, dur, stats) = simulate_5v5(&picks, level, seed);
                        local_dur += f64::from(dur);
                        for seat in 0..10 {
                            let (champ, _) = picks[seat];
                            local[champ].add(&stats[seat]);
                        }
                    }
                    (local, local_dur)
                }));
            }
            for h in handles {
                let (local, ld) = h.join().unwrap();
                dur_sum += ld;
                for c in 0..n_champs {
                    merged[c].add(&local[c]);
                }
            }
        });
        avg_duration[li] = dur_sum / fights_per_level as f64;
        by_level[li] = merged;
    }

    // Aggregate overall stats.
    let mut overall = vec![ChampAcc::default(); n_champs];
    for li in 0..LEVELS.len() {
        for c in 0..n_champs {
            overall[c].add(&by_level[li][c]);
        }
    }

    // 1. Fight duration & Class summary table.
    println!("--- Average 5v5 Teamfight Duration ---");
    for (li, &lvl) in LEVELS.iter().enumerate() {
        println!("  Level {:>2}: {:>5.2}s", lvl, avg_duration[li]);
    }
    println!();

    let classes = [
        Class::Frontline,
        Class::Skirmisher,
        Class::Assassin,
        Class::Carry,
        Class::Caster,
        Class::Control,
        Class::Support,
    ];
    println!("--- Class Win Rates by Level ---");
    println!(
        "  {:<12} {:>4} | {:>6} {:>6} {:>6} {:>6} | {:>6} | {:>7} {:>7} {:>6}",
        "Class", "Cnt", "Lv3%", "Lv6%", "Lv11%", "Lv16%", "ALL%", "AvgDmg", "Taken", "Mend"
    );
    for cls in classes {
        let members: Vec<usize> = (0..n_champs).filter(|&c| class_of(c) == cls).collect();
        let mut l_wr = [0.0_f64; 4];
        for li in 0..4 {
            let mut acc = ChampAcc::default();
            for &c in &members {
                acc.add(&by_level[li][c]);
            }
            l_wr[li] = acc.wr();
        }
        let mut tot = ChampAcc::default();
        for &c in &members {
            tot.add(&overall[c]);
        }
        let f = f64::from(tot.fights.max(1));
        println!(
            "  {:<12} {:>4} | {:>5.1}% {:>5.1}% {:>5.1}% {:>5.1}% | {:>5.1}% | {:>7.0} {:>7.0} {:>6.0}",
            cls.name(),
            members.len(),
            l_wr[0],
            l_wr[1],
            l_wr[2],
            l_wr[3],
            tot.wr(),
            tot.damage / f,
            tot.taken / f,
            tot.mended / f
        );
    }
    println!();

    // 2. Full 50-champion table sorted by Overall WR descending.
    let mut order: Vec<usize> = (0..n_champs).collect();
    order.sort_by(|&a, &b| overall[b].wr().total_cmp(&overall[a].wr()));

    println!("--- All 50 Champions Sorted by Overall Teamfight Win Rate ---");
    println!(
        "  {:>2} {:<12} {:<10} | {:>5} {:>5} {:>5} {:>5} | {:>6} | {:>6} {:>6} {:>5} | {:>4} | {:>4}",
        "#", "Champion", "Class", "Lv3", "Lv6", "Lv11", "Lv16", "ALL%", "Dmg", "Taken", "Mend", "Surv", "N"
    );
    let mut wrs = Vec::with_capacity(n_champs);
    let mut out_all = 0usize;
    let mut out_lvl = 0usize;
    let mut outliers: BTreeMap<usize, String> = BTreeMap::new();
    for &c in &order {
        let o = &overall[c];
        let wr = o.wr();
        wrs.push(wr);
        let l = [
            by_level[0][c].wr(),
            by_level[1][c].wr(),
            by_level[2][c].wr(),
            by_level[3][c].wr(),
        ];
        let f = f64::from(o.fights.max(1));
        let surv = 100.0 * f64::from(o.survived) / f;
        let flag = if wr > 55.0 {
            out_all += 1;
            " ++OP"
        } else if wr < 45.0 {
            out_all += 1;
            " --UP"
        } else if l.iter().any(|&v| v > 59.0 || v < 41.0) {
            out_lvl += 1;
            " ~LVL"
        } else {
            ""
        };
        if !flag.is_empty() {
            outliers.insert(
                c,
                format!(
                    "{:<12} ({:<10}): ALL={:>5.1}% [Lv3={:>4.1}% Lv6={:>4.1}% Lv11={:>4.1}% Lv16={:>4.1}%] Dmg={:.0} Tkn={:.0} Mnd={:.0}{flag}",
                    CHAMPIONS[c],
                    class_of(c).name(),
                    wr,
                    l[0],
                    l[1],
                    l[2],
                    l[3],
                    o.damage / f,
                    o.taken / f,
                    o.mended / f
                ),
            );
        }
        println!(
            "  {:>2} {:<12} {:<10} | {:>4.1}% {:>4.1}% {:>4.1}% {:>4.1}% | {:>5.1}% | {:>6.0} {:>6.0} {:>5.0} | {:>3.0}% | {:>4}{}",
            c,
            CHAMPIONS[c],
            class_of(c).name(),
            l[0],
            l[1],
            l[2],
            l[3],
            wr,
            o.damage / f,
            o.taken / f,
            o.mended / f,
            surv,
            o.fights,
            flag
        );
    }

    let mean = wrs.iter().sum::<f64>() / wrs.len() as f64;
    let std = (wrs.iter().map(|w| (w - mean).powi(2)).sum::<f64>() / wrs.len() as f64).sqrt();
    let min_wr = wrs.iter().copied().fold(f64::INFINITY, f64::min);
    let max_wr = wrs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    println!(
        "\n=== Balance Summary ===\n\
         Overall WR StdDev: {:.2}% | Range: {:.1}% .. {:.1}% (Spread: {:.1}%)\n\
         Outside [45%, 55%] overall: {out_all}/50 | Level-specific spikes (>59% or <41%): {out_lvl}/50",
        std,
        min_wr,
        max_wr,
        max_wr - min_wr
    );
}
