//! Positional 5v5 Summit Champion Balance Simulator & Role Probe Suite.
//!
//! Runs multi-threaded side-swapped 5v5 Summit matches with every one of the
//! 50 champions in their proper position (`Top`, `Bottom Carry`, `Bottom Support`,
//! `Roamer`, `Mid`) plus 4 role-identity micro-probes:
//!   1. Assassin burst + post-burst downtime check vs Lv11 Carry
//!   2. Support save check (Carry + Support vs Assassin full burst)
//!   3. Late-game Carry DPS check (Lv16 4-item Carry vs Frontline)
//!   4. Top-lane waveclear speed check (Lv6 1-item Top vs full wave)
use party::bout::{Bout, Contestant, Input};
use party::pet_arena::{
    self, AXLBLOOM, BOREALIS, BUNKERCRAB, CHAMPIONS, CHAMPION_STATS, CHINCHIME,
    CINDERCLAW, CINDER_CENSER, CLOCKOWL, CRAGBEAVER, Class, DUSKQUILL, ECHOJAY, ECHO_BELL,
    FLEET_SKATES, FLICKERFANG, FLINTFINCH, GALE_BOW, GLASSVEIL, GLIMMERBELL, GOSSAMER, GRITFANG,
    HONEYGRIT, HOOKBILL, IRONPAW, JOLTHARE, KESTREL, KETTLESHELL, LOOMMOTH, MIRETOAD, NIGHTLYNX,
    PEBBLEPOP, PRISMINK, PUFFGUARD, PetArena, QUILLSTRIDE, QUIRKYBILL, RIMEBULL, RUMBLEHORN,
    SHATTERFANG, SLEETJAW, SNAPCLAW, SNAPJAWS, SOOTBARREL, SOOTWHISKER, SPITJET, STARWEAVER,
    STAR_CORE, StagedFighter, TEMPEST_QUIVER, THORNPIERCER, TINKERTUSK, TUSKRAM, VESPERWING,
    VOID_NEEDLE, ITEMS, ItemTier, recommended_build, stat_value,
};
use serde::Serialize;
use std::env;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const TOP_POOL: &[usize] = &[
    3,           // Thornhide (Frontline)
    CINDERCLAW,  // 16 (Skirmisher)
    RUMBLEHORN,  // 21 (Skirmisher)
    IRONPAW,     // 25 (Skirmisher)
    GRITFANG,    // 27 (Skirmisher)
    CRAGBEAVER,  // 28 (Frontline)
    KETTLESHELL, // 30 (Skirmisher)
    HONEYGRIT,   // 32 (Frontline)
    PUFFGUARD,   // 44 (Frontline)
    BUNKERCRAB,  // 45 (Frontline)
];

const CARRY_POOL: &[usize] = &[
    5,          // Voltkit (Carry)
    FLINTFINCH, // 10 (Carry)
    TINKERTUSK, // 17 (Carry)
    KESTREL,    // 20 (Carry)
    SOOTBARREL, // 37 (Bot APC Carry)
    CLOCKOWL,   // 40 (Bot Sniper Carry)
    SPITJET,    // 41 (Carry)
    PEBBLEPOP,  // 42 (Carry)
    SNAPCLAW,   // 43 (Carry)
];

const SUPPORT_POOL: &[usize] = &[
    4,           // Misttail (Enchanter)
    8,           // Tidemink (Enchanter)
    HOOKBILL,    // 11 (Tank Support)
    GLIMMERBELL, // 15 (Enchanter)
    MIRETOAD,    // 18 (Tank Support)
    BOREALIS,    // 23 (Tank Support)
    RIMEBULL,    // 26 (Tank Support)
    CHINCHIME,   // 47 (Enchanter)
    AXLBLOOM,    // 48 (Enchanter)
];

const ROAMER_POOL: &[usize] = &[
    1,           // Shadepaw (Assassin)
    7,           // Sunhound (Jungle Skirmisher)
    SLEETJAW,    // 12 (Assassin)
    DUSKQUILL,   // 13 (Assassin)
    NIGHTLYNX,   // 24 (Assassin)
    SNAPJAWS,    // 31 (Jungle Skirmisher)
    QUILLSTRIDE, // 33 (Jungle Skirmisher)
    GLASSVEIL,   // 34 (Assassin)
    FLICKERFANG, // 36 (Assassin)
    TUSKRAM,     // 46 (Jungle Tank)
];

const MID_POOL: &[usize] = &[
    0,           // Cinderfox (Caster)
    2,           // Runewisp (Caster)
    6,           // Frostmole (Control)
    PRISMINK,    // 9 (Control)
    JOLTHARE,    // 14 (Caster)
    STARWEAVER,  // 19 (Control)
    SOOTWHISKER, // 22 (Caster)
    VESPERWING,  // 29 (Mid Assassin)
    ECHOJAY,     // 35 (Mid Assassin)
    GOSSAMER,    // 38 (Control)
    LOOMMOTH,    // 39 (Caster)
    QUIRKYBILL,  // 49 (Control)
];

const ASSASSIN_IDS: &[usize] = &[
    1,           // Shadepaw
    SLEETJAW,    // 12
    DUSKQUILL,   // 13
    NIGHTLYNX,   // 24
    VESPERWING,  // 29
    GLASSVEIL,   // 34
    ECHOJAY,     // 35
    FLICKERFANG, // 36
];

const POOLS: [&[usize]; 5] = [TOP_POOL, CARRY_POOL, SUPPORT_POOL, ROAMER_POOL, MID_POOL];
const POS_NAMES: [&str; 5] = ["Top", "Carry", "Support", "Roamer", "Mid"];

#[derive(Clone, Copy)]
struct Rng(u64);
impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let x = self.0;
        x ^ (x >> 32)
    }
    fn shuffle(&mut self, slice: &mut [usize]) {
        for i in (1..slice.len()).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            slice.swap(i, j);
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
struct ChampAcc {
    id: usize,
    name: String,
    class: String,
    position: String,
    games: u32,
    wins: u32,
    kills: u64,
    deaths: u64,
    assists: u64,
    damage_dealt: f64,
    damage_taken: f64,
    structure_damage: f64,
    mended: f64,
    last_hits: u64,
    gold: u64,
    total_seconds: f64,
    level_sum: u64,
}

#[derive(Clone, Debug, Serialize)]
struct ChampSummary {
    id: usize,
    name: String,
    class: String,
    position: String,
    games: u32,
    wins: u32,
    win_rate: f64,
    avg_kills: f64,
    avg_deaths: f64,
    avg_assists: f64,
    kda: f64,
    dpm: f64,
    taken_pm: f64,
    mended_pm: f64,
    struct_dmg: f64,
    cs_pm: f64,
    gold_pm: f64,
    avg_level: f64,
}

#[derive(Clone, Debug, Serialize)]
struct AssassinProbe {
    id: usize,
    name: String,
    burst_3_5s_share: f64,
    post_burst_4s_dps: f64,
    burst_dps: f64,
    downtime_ratio: f64,
}

#[derive(Clone, Debug, Serialize)]
struct SupportSaveProbe {
    support_id: usize,
    support_name: String,
    vs_shadepaw_survived: bool,
    vs_shadepaw_carry_hp_pct: f64,
    vs_sleetjaw_survived: bool,
    vs_sleetjaw_carry_hp_pct: f64,
}

#[derive(Clone, Debug, Serialize)]
struct CarryDpsProbe {
    id: usize,
    name: String,
    lv16_dps_vs_tank: f64,
    ttk_vs_tank_s: f64,
}

#[derive(Clone, Debug, Serialize)]
struct TopWaveclearProbe {
    id: usize,
    name: String,
    class: String,
    clear_seconds: f64,
}

#[derive(Clone, Debug, Serialize)]
struct OffBuildProbe {
    id: usize,
    name: String,
    class: String,
    ad_dps_vs_tank: f64,
    ap_dps_vs_tank: f64,
    ad_op: bool,
    ap_op: bool,
}

#[derive(Clone, Debug, Serialize)]
struct ItemSummary {
    id: usize,
    name: String,
    class: String,
    cost: u16,
    stat_eff_pct: f64,
    games: u32,
    wins: u32,
    win_rate: f64,
    pick_rate: f64,
}

#[derive(Clone, Debug, Serialize)]
struct ItemCombatProbe {
    id: usize,
    name: String,
    class: String,
    cost: u16,
    stat_eff_pct: f64,
    metric_label: String,
    metric_value: f64,
}

#[derive(Clone, Debug, Serialize)]
struct MatchSpec {
    seed: u64,
    blue: Vec<usize>,
    red: Vec<usize>,
}

#[derive(Clone, Debug, Serialize)]
struct BalanceReport {
    mode: String,
    round_seed: u64,
    matches_run: usize,
    avg_match_minutes: f64,
    blue_win_rate: f64,
    elapsed_seconds: f64,
    champions: Vec<ChampSummary>,
    items: Vec<ItemSummary>,
    item_probes: Vec<ItemCombatProbe>,
    assassin_probes: Vec<AssassinProbe>,
    support_probes: Vec<SupportSaveProbe>,
    carry_probes: Vec<CarryDpsProbe>,
    top_waveclear_probes: Vec<TopWaveclearProbe>,
    offbuild_probes: Vec<OffBuildProbe>,
}

fn primary_position(champ: usize) -> usize {
    for (pos, pool) in POOLS.iter().enumerate() {
        if pool.contains(&champ) {
            return pos;
        }
    }
    4
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SimMode {
    Positional,
    Flex,
    Random,
    Rush,
    Yuletide,
    Short,
    Showdown(usize),
    Train,
    Duel,
    DuelRoles,
}

fn build_schedule(pairs: usize, base_seed: u64, mode: SimMode) -> Vec<MatchSpec> {
    let mut rng = Rng(base_seed ^ 0x517C_C1B7_2722_0A95);
    let mut counts = [0u32; 50];
    let mut pos_counts = [[0u32; 5]; 50];
    let mut specs = Vec::with_capacity(pairs * 2);
    let flex_pools: [Vec<usize>; 5] = std::array::from_fn(|pos| {
        (0..CHAMPIONS.len())
            .filter(|&c| pet_arena::champion_positions(c)[1] == pos)
            .collect()
    });
    // 4v4 Clash real role buckets from CHAMPION_POSITIONS:
    // primary role if 0..4, else secondary role for Mid champions (all 50 play real 4v4 seats!).
    let rush_pools: [Vec<usize>; 4] = std::array::from_fn(|pos| {
        (0..CHAMPIONS.len())
            .filter(|&c| {
                let [pri, sec] = pet_arena::champion_positions(c);
                pri == pos || (pri == 4 && sec == pos)
            })
            .collect()
    });

    for pair_idx in 0..pairs {
        let (blue, red): (Vec<usize>, Vec<usize>) = match mode {
            SimMode::Duel => {
                let mut candidates: Vec<usize> = (0..50).collect();
                rng.shuffle(&mut candidates);
                candidates.sort_by_key(|&c| counts[c]);
                let a = candidates[0];
                let b = candidates[1];
                counts[a] += 2;
                counts[b] += 2;
                (vec![a], vec![b])
            }
            SimMode::DuelRoles => {
                // Role-matched 1v1: main vs main or main vs secondary flex role.
                let mut candidates: Vec<usize> = (0..50).collect();
                rng.shuffle(&mut candidates);
                candidates.sort_by_key(|&c| counts[c]);
                let a = candidates[0];
                let a_pri = pet_arena::champion_positions(a)[0];
                let mut foes: Vec<usize> = (0..50)
                    .filter(|&c| {
                        c != a && {
                            let [bp, bs] = pet_arena::champion_positions(c);
                            bp == a_pri || bs == a_pri
                        }
                    })
                    .collect();
                rng.shuffle(&mut foes);
                foes.sort_by_key(|&c| counts[c]);
                let b = foes[0];
                counts[a] += 2;
                counts[b] += 2;
                (vec![a], vec![b])
            }
            SimMode::Short | SimMode::Showdown(_) => {
                let side = match mode {
                    SimMode::Showdown(n) => n.max(1),
                    _ => 3,
                };
                let mut b = vec![0usize; side];
                let mut r = vec![0usize; side];
                let mut used = [false; 50];
                for pos in 0..side {
                    let mut candidates: Vec<usize> = (0..50).filter(|&c| !used[c]).collect();
                    rng.shuffle(&mut candidates);
                    candidates.sort_by_key(|&c| counts[c]);
                    let a = candidates[0];
                    let x = candidates[1];
                    used[a] = true;
                    used[x] = true;
                    b[pos] = a;
                    r[pos] = x;
                    counts[a] += 2;
                    counts[x] += 2;
                }
                (b, r)
            }
            SimMode::Rush | SimMode::Yuletide => {
                let mut b = vec![0usize; 4];
                let mut r = vec![0usize; 4];
                for pos in 0..4 {
                    let mut candidates = rush_pools[pos].clone();
                    rng.shuffle(&mut candidates);
                    candidates.sort_by_key(|&c| counts[c]);
                    b[pos] = candidates[0];
                    r[pos] = candidates[1];
                    counts[candidates[0]] += 2;
                    counts[candidates[1]] += 2;
                }
                (b, r)
            }
            SimMode::Random => {
                let mut b = vec![0usize; 5];
                let mut r = vec![0usize; 5];
                let mut used = [false; 50];
                for pos in 0..5 {
                    let mut candidates: Vec<usize> = (0..50).filter(|&c| !used[c]).collect();
                    rng.shuffle(&mut candidates);
                    candidates.sort_by_key(|&c| (pos_counts[c][pos], counts[c]));
                    let a = candidates[0];
                    let x = candidates[1];
                    used[a] = true;
                    used[x] = true;
                    b[pos] = a;
                    r[pos] = x;
                    counts[a] += 2;
                    counts[x] += 2;
                    pos_counts[a][pos] += 2;
                    pos_counts[x][pos] += 2;
                }
                (b, r)
            }
            SimMode::Positional | SimMode::Flex | SimMode::Train => {
                let mut b = vec![0usize; 5];
                let mut r = vec![0usize; 5];
                for pos in 0..5 {
                    let mut candidates: Vec<usize> = if mode == SimMode::Flex {
                        flex_pools[pos].clone()
                    } else {
                        POOLS[pos].to_vec()
                    };
                    rng.shuffle(&mut candidates);
                    candidates.sort_by_key(|&c| counts[c]);
                    b[pos] = candidates[0];
                    r[pos] = candidates[1];
                    counts[candidates[0]] += 2;
                    counts[candidates[1]] += 2;
                }
                (b, r)
            }
        };
        let seed_a = base_seed.wrapping_add((pair_idx as u64) * 9973 + 17);
        let seed_b = base_seed.wrapping_add((pair_idx as u64) * 9973 + 5003);
        specs.push(MatchSpec {
            seed: seed_a,
            blue: blue.clone(),
            red: red.clone(),
        });
        specs.push(MatchSpec {
            seed: seed_b,
            blue: red,
            red: blue,
        });
    }
    specs
}

fn simulate_match(spec: &MatchSpec, mode: SimMode, max_match_seconds: f32) -> (Option<u8>, f32, Vec<pet_arena::ChampionReport>) {
    let team_size = spec.blue.len() as u8;
    let total_seats = team_size * 2;
    let contestants: Vec<Contestant> = (0..total_seats)
        .map(|seat| Contestant::bot(seat, 0.85).on_team(seat / team_size))
        .collect();
    let mut game = match mode {
        SimMode::Duel | SimMode::DuelRoles => PetArena::new_crown_duel(&contestants, spec.seed),
        SimMode::Short => PetArena::new_short(&contestants, spec.seed),
        SimMode::Showdown(side) => PetArena::new_showdown(&contestants, spec.seed, side),
        SimMode::Train => PetArena::new_train(&contestants, spec.seed),
        SimMode::Rush => PetArena::new(1, &contestants, spec.seed),
        SimMode::Yuletide => PetArena::new_yule(&contestants, spec.seed),
        SimMode::Positional | SimMode::Flex | SimMode::Random => PetArena::new_summit(&contestants, spec.seed),
    };
    game.set_team_lineups(&spec.blue, &spec.red);
    let dt = 1.0 / 20.0;
    let max_ticks = ((pet_arena::DRAFT + max_match_seconds) / dt) as usize;
    let mut events = Vec::new();
    let mut inputs = Vec::with_capacity(total_seats as usize);
    for _ in 0..max_ticks {
        inputs.clear();
        for seat in 0..total_seats {
            inputs.push((seat, game.bot_input(seat, dt)));
        }
        game.step(&inputs, dt, &mut events);
        events.clear();
        if game.placements().is_some() {
            break;
        }
    }
    let rep = game.report();
    let winner = rep.winner.or_else(|| {
        if (rep.crown_hp[0] - rep.crown_hp[1]).abs() > 1.0 {
            Some(if rep.crown_hp[0] > rep.crown_hp[1] { 0 } else { 1 })
        } else {
            let blue_gold: u32 = rep.champions.iter().filter(|c| c.team == 0).map(|c| c.earned).sum();
            let red_gold: u32 = rep.champions.iter().filter(|c| c.team == 1).map(|c| c.earned).sum();
            Some(if blue_gold >= red_gold { 0 } else { 1 })
        }
    });
    (winner, rep.seconds.max(1.0), rep.champions)
}

fn run_assassin_probes() -> Vec<AssassinProbe> {
    let mut out = Vec::new();
    let dt = 1.0 / 30.0;
    for &assassin in ASSASSIN_IDS {
        let a_build = recommended_build(assassin, Some(3));
        let c_build = recommended_build(5, Some(1));
        let a_items = vec![a_build.boots, a_build.core[0], a_build.core[1]];
        let c_items = vec![c_build.boots, c_build.core[0], c_build.core[1]];
        let fighters = [
            StagedFighter {
                champion: assassin,
                level: 11,
                items: a_items,
                team: 0,
                at: (0.0, 0.0),
            },
            StagedFighter {
                champion: 5, // Voltkit Carry
                level: 11,
                items: c_items,
                team: 1,
                at: (3.2, 0.0),
            },
        ];
        let mut game = PetArena::new_stage(&fighters, true, 700 + assassin as u64);
        let carry_max = game.staged_stats(1).unwrap().0.health;
        let mut events = Vec::new();
        let mut dmg_burst = 0.0f64;
        let mut dmg_post = 0.0f64;
        // Phase 1: 3.5s burst window (target stands still / kites slightly without killing assassin)
        let mut t = 0.0f32;
        while t < 7.5 {
            let hp_before = game.staged_stats(1).unwrap().1;
            let a_in = game.focus_input(0, Some(1), true);
            game.step(&[(0, a_in), (1, Input::default())], dt, &mut events);
            let hp_after = game.staged_stats(1).unwrap().1;
            let dealt = (hp_before - hp_after).max(0.0) as f64;
            if t < 3.5 {
                dmg_burst += dealt;
            } else {
                dmg_post += dealt;
            }
            // If Carry dropped very low during burst, refill only after 3.5s so we can measure post-burst downtime DPS!
            if t >= 3.5 && hp_after < carry_max * 0.25 {
                // Step only measures remaining HP; avoid KO ending measurement
                break;
            }
            events.clear();
            t += dt;
        }
        let burst_dps = dmg_burst / 3.5;
        let post_secs = (t - 3.5).max(0.5) as f64;
        let post_dps = dmg_post / post_secs;
        out.push(AssassinProbe {
            id: assassin,
            name: CHAMPIONS[assassin].to_string(),
            burst_3_5s_share: (dmg_burst / carry_max as f64).min(1.5),
            burst_dps,
            post_burst_4s_dps: post_dps,
            downtime_ratio: if burst_dps > 1.0 { post_dps / burst_dps } else { 1.0 },
        });
    }
    out
}

fn run_support_probes() -> Vec<SupportSaveProbe> {
    SUPPORT_POOL
        .iter()
        .map(|&sup| {
            let (s1, hp1) = PetArena::support_save_probe(1, sup, 900 + sup as u64); // vs Shadepaw
            let (s2, hp2) = PetArena::support_save_probe(SLEETJAW, sup, 1100 + sup as u64); // vs Sleetjaw
            SupportSaveProbe {
                support_id: sup,
                support_name: CHAMPIONS[sup].to_string(),
                vs_shadepaw_survived: s1,
                vs_shadepaw_carry_hp_pct: hp1,
                vs_sleetjaw_survived: s2,
                vs_sleetjaw_carry_hp_pct: hp2,
            }
        })
        .collect()
}

fn run_carry_probes() -> Vec<CarryDpsProbe> {
    let dt = 1.0 / 30.0;
    let tank_build = recommended_build(3, Some(0)); // Thornhide
    let tank_items = vec![
        tank_build.boots,
        tank_build.core[0],
        tank_build.core[1],
        tank_build.core[2],
        tank_build.core[3],
    ];
    CARRY_POOL
        .iter()
        .map(|&carry| {
            let cb = recommended_build(carry, Some(1));
            let c_items = vec![cb.boots, cb.core[0], cb.core[1], cb.core[2], cb.core[3]];
            let fighters = [
                StagedFighter {
                    champion: carry,
                    level: 16,
                    items: c_items,
                    team: 0,
                    at: (0.0, 0.0),
                },
                StagedFighter {
                    champion: 3, // Thornhide Tank
                    level: 16,
                    items: tank_items.clone(),
                    team: 1,
                    at: (5.2, 0.0),
                },
            ];
            let mut game = PetArena::new_stage(&fighters, true, 1200 + carry as u64);
            let tank_max = game.staged_stats(1).unwrap().0.health as f64;
            let mut events = Vec::new();
            let mut t = 0.0f32;
            let mut killed = false;
            while t < 20.0 {
                let c_in = game.focus_input(0, Some(1), true);
                game.step(&[(0, c_in), (1, Input::default())], dt, &mut events);
                if events
                    .iter()
                    .any(|e| e["kind"] == "pet_arena_ko" && e["victim"] == 1)
                {
                    killed = true;
                    break;
                }
                events.clear();
                t += dt;
            }
            let remaining = if killed {
                0.0
            } else {
                game.staged_stats(1).map_or(0.0, |(_, hp)| hp as f64)
            };
            let dealt = (tank_max - remaining).max(1.0);
            let dps = dealt / t.max(0.1) as f64;
            CarryDpsProbe {
                id: carry,
                name: CHAMPIONS[carry].to_string(),
                lv16_dps_vs_tank: dps,
                ttk_vs_tank_s: if killed { t as f64 } else { tank_max / dps },
            }
        })
        .collect()
}

fn run_top_waveclear_probes() -> Vec<TopWaveclearProbe> {
    TOP_POOL
        .iter()
        .map(|&top| {
            let b = recommended_build(top, Some(0));
            let items = vec![b.boots, b.core[0]];
            let secs = PetArena::waveclear_probe(top, 6, &items, 1500 + top as u64);
            TopWaveclearProbe {
                id: top,
                name: CHAMPIONS[top].to_string(),
                class: CHAMPION_STATS[top].class.name().to_string(),
                clear_seconds: secs as f64,
            }
        })
        .collect()
}

fn run_offbuild_probes() -> Vec<OffBuildProbe> {
    let dt = 1.0 / 30.0;
    let tank_build = recommended_build(3, Some(0));
    let tank_items = vec![
        tank_build.boots,
        tank_build.core[0],
        tank_build.core[1],
        tank_build.core[2],
        tank_build.core[3],
    ];
    let ad_items = vec![FLEET_SKATES, GALE_BOW, TEMPEST_QUIVER, THORNPIERCER, SHATTERFANG];
    let ap_items = vec![FLEET_SKATES, ECHO_BELL, STAR_CORE, VOID_NEEDLE, CINDER_CENSER];
    let measure = |champ: usize, items: &[usize], seed: u64| -> f64 {
        let fighters = [
            StagedFighter { champion: champ, level: 16, items: items.to_vec(), team: 0, at: (0.0, 0.0) },
            StagedFighter { champion: 3, level: 16, items: tank_items.clone(), team: 1, at: (4.2, 0.0) },
        ];
        let mut game = PetArena::new_stage(&fighters, true, seed);
        let tank_max = game.staged_stats(1).unwrap().0.health as f64;
        let mut events = Vec::new();
        let mut t = 0.0f32;
        let mut killed = false;
        while t < 15.0 {
            let c_in = game.focus_input(0, Some(1), true);
            game.step(&[(0, c_in), (1, Input::default())], dt, &mut events);
            if events.iter().any(|e| e["kind"] == "pet_arena_ko" && e["victim"] == 1) {
                killed = true;
                break;
            }
            events.clear();
            t += dt;
        }
        let remaining = if killed { 0.0 } else { game.staged_stats(1).map_or(0.0, |(_, hp)| hp as f64) };
        (tank_max - remaining).max(1.0) / t.max(0.1) as f64
    };
    (0..CHAMPIONS.len())
        .map(|champ| {
            let cls = CHAMPION_STATS[champ].class;
            let ad_dps = measure(champ, &ad_items, 2200 + champ as u64);
            let ap_dps = measure(champ, &ap_items, 2400 + champ as u64);
            let is_ad_carry = cls == Class::Carry;
            let is_ap_carry = matches!(cls, Class::Caster | Class::Control) || matches!(champ, VESPERWING | ECHOJAY);
            OffBuildProbe {
                id: champ,
                name: CHAMPIONS[champ].to_string(),
                class: cls.name().to_string(),
                ad_dps_vs_tank: ad_dps,
                ap_dps_vs_tank: ap_dps,
                ad_op: !is_ad_carry && ad_dps > 315.0,
                ap_op: !is_ap_carry && ap_dps > 315.0,
            }
        })
        .collect()
}

fn run_item_probes() -> Vec<ItemCombatProbe> {
    let dt = 1.0 / 30.0;
    let mut out = Vec::new();
    for (id, spec) in ITEMS.iter().enumerate() {
        if spec.tier != ItemTier::Finished {
            continue;
        }
        let eff = stat_value(&spec.stats) as f64 / f64::from(spec.cost).max(1.0) * 100.0;
        let (label, val) = match spec.class {
            "Attack" => {
                let fighters = [
                    StagedFighter { champion: 5, level: 11, items: vec![FLEET_SKATES, id], team: 0, at: (0.0, 0.0) },
                    StagedFighter { champion: 3, level: 11, items: vec![FLEET_SKATES, pet_arena::STONEHIDE_PLATE], team: 1, at: (5.2, 0.0) },
                ];
                let mut game = PetArena::new_stage(&fighters, true, 3100 + id as u64);
                let max_hp = game.staged_stats(1).unwrap().0.health as f64;
                let mut events = Vec::new();
                let mut t = 0.0f32;
                while t < 12.0 {
                    let inp = game.focus_input(0, Some(1), true);
                    game.step(&[(0, inp), (1, Input::default())], dt, &mut events);
                    if events.iter().any(|e| e["kind"] == "pet_arena_ko" && e["victim"] == 1) { break; }
                    events.clear();
                    t += dt;
                }
                let rem = game.staged_stats(1).map_or(0.0, |(_, hp)| hp as f64);
                ("Lv11 Voltkit DPS", (max_hp - rem).max(0.0) / t.max(0.1) as f64)
            }
            "Spell" => {
                let fighters = [
                    StagedFighter { champion: 0, level: 11, items: vec![FLEET_SKATES, id], team: 0, at: (0.0, 0.0) },
                    StagedFighter { champion: 3, level: 11, items: vec![FLEET_SKATES, pet_arena::SPELLBREAK_SHROUD], team: 1, at: (5.4, 0.0) },
                ];
                let mut game = PetArena::new_stage(&fighters, true, 3200 + id as u64);
                let max_hp = game.staged_stats(1).unwrap().0.health as f64;
                let mut events = Vec::new();
                let mut t = 0.0f32;
                while t < 12.0 {
                    let inp = game.focus_input(0, Some(1), true);
                    game.step(&[(0, inp), (1, Input::default())], dt, &mut events);
                    if events.iter().any(|e| e["kind"] == "pet_arena_ko" && e["victim"] == 1) { break; }
                    events.clear();
                    t += dt;
                }
                let rem = game.staged_stats(1).map_or(0.0, |(_, hp)| hp as f64);
                ("Lv11 Cinderfox DPS", (max_hp - rem).max(0.0) / t.max(0.1) as f64)
            }
            "Defence" => {
                let fighters = [
                    StagedFighter { champion: 3, level: 11, items: vec![FLEET_SKATES, id], team: 0, at: (0.0, 0.0) },
                    StagedFighter { champion: 5, level: 11, items: vec![FLEET_SKATES, GALE_BOW, THORNPIERCER], team: 1, at: (5.2, 0.0) },
                    StagedFighter { champion: 0, level: 11, items: vec![FLEET_SKATES, STAR_CORE], team: 1, at: (5.2, 1.5) },
                ];
                let mut game = PetArena::new_stage(&fighters, true, 3300 + id as u64);
                let mut events = Vec::new();
                let mut t = 0.0f32;
                while t < 20.0 {
                    let i0 = game.focus_input(0, Some(1), true);
                    let i1 = game.focus_input(1, Some(0), true);
                    let i2 = game.focus_input(2, Some(0), true);
                    game.step(&[(0, i0), (1, i1), (2, i2)], dt, &mut events);
                    if events.iter().any(|e| e["kind"] == "pet_arena_ko" && e["victim"] == 0) { break; }
                    events.clear();
                    t += dt;
                }
                ("Survive vs AD+AP (s)", t as f64)
            }
            _ => {
                // Support item: Lv11 Misttail + Voltkit vs Shadepaw!
                let fighters = [
                    StagedFighter { champion: 4, level: 11, items: vec![FLEET_SKATES, id], team: 0, at: (0.0, 0.0) },
                    StagedFighter { champion: 5, level: 11, items: vec![FLEET_SKATES, GALE_BOW], team: 0, at: (2.0, 0.0) },
                    StagedFighter { champion: 1, level: 11, items: vec![FLEET_SKATES, pet_arena::NIGHT_EDGE, SHATTERFANG], team: 1, at: (4.5, 0.0) },
                ];
                let mut game = PetArena::new_stage(&fighters, true, 3400 + id as u64);
                let carry_max = game.staged_stats(1).unwrap().0.health as f64;
                let mut min_hp = carry_max;
                let mut events = Vec::new();
                let mut t = 0.0f32;
                while t < 6.0 {
                    let i0 = game.focus_input(0, Some(2), true);
                    let i2 = game.focus_input(2, Some(1), true);
                    game.step(&[(0, i0), (1, Input::default()), (2, i2)], dt, &mut events);
                    let cur = game.staged_stats(1).map_or(0.0, |(_, hp)| hp as f64);
                    if cur < min_hp { min_hp = cur; }
                    events.clear();
                    t += dt;
                }
                ("Carry minHP% vs Dive", min_hp / carry_max.max(1.0) * 100.0)
            }
        };
        out.push(ItemCombatProbe {
            id,
            name: spec.name.to_string(),
            class: spec.class.to_string(),
            cost: spec.cost,
            stat_eff_pct: eff,
            metric_label: label.to_string(),
            metric_value: val,
        });
    }
    out
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut pairs: usize = 54;
    let mut seed: u64 = 20261126;
    let mut max_mins: f32 = 48.0;
    let mut json_out: Option<String> = None;
    let mut mode = SimMode::Positional;
    let mut threads: usize = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--pairs" if i + 1 < args.len() => {
                pairs = args[i + 1].parse().unwrap_or(pairs);
                i += 2;
            }
            "--seed" if i + 1 < args.len() => {
                seed = args[i + 1].parse().unwrap_or(seed);
                i += 2;
            }
            "--max-mins" if i + 1 < args.len() => {
                max_mins = args[i + 1].parse().unwrap_or(max_mins);
                i += 2;
            }
            "--threads" if i + 1 < args.len() => {
                threads = args[i + 1].parse().unwrap_or(threads).max(1);
                i += 2;
            }
            "--json" if i + 1 < args.len() => {
                json_out = Some(args[i + 1].clone());
                i += 2;
            }
            "--random-roles" => {
                mode = SimMode::Random;
                i += 1;
            }
            "--flex-roles" => {
                mode = SimMode::Flex;
                i += 1;
            }
            "--rush" => {
                mode = SimMode::Rush;
                if max_mins > 44.0 { max_mins = 42.0; }
                i += 1;
            }
            "--yule" | "--yuletide" => {
                mode = SimMode::Yuletide;
                if max_mins > 46.0 { max_mins = 46.0; }
                i += 1;
            }
            "--short" => {
                mode = SimMode::Short;
                if max_mins > 22.0 { max_mins = 20.0; }
                i += 1;
            }
            "--showdown" if i + 1 < args.len() => {
                let side = args[i + 1].parse::<usize>().unwrap_or(3).max(1);
                mode = SimMode::Showdown(side);
                let target_cap = ((side as f32) * 8.0).max(16.0);
                if max_mins > target_cap { max_mins = target_cap; }
                i += 2;
            }
            "--train" => {
                mode = SimMode::Train;
                if max_mins < 48.0 { max_mins = 48.0; }
                i += 1;
            }
            "--duel" => {
                mode = SimMode::Duel;
                if max_mins > 14.0 { max_mins = 14.0; }
                i += 1;
            }
            "--duel-roles" => {
                mode = SimMode::DuelRoles;
                if max_mins > 14.0 { max_mins = 14.0; }
                i += 1;
            }
            _ => i += 1,
        }
    }

    // Verify all 50 champions are covered
    let total_pooled: usize = POOLS.iter().map(|p| p.len()).sum();
    assert_eq!(total_pooled, CHAMPIONS.len(), "All 50 champions must be pooled");

    let start = Instant::now();
    let schedule = build_schedule(pairs, seed, mode);
    let total_matches = schedule.len();
    let next_idx = AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<(Option<u8>, f32, Vec<pet_arena::ChampionReport>)>> =
        std::sync::Mutex::new(Vec::with_capacity(total_matches));

    let (mode_upper, mode_code): (String, String) = match mode {
        SimMode::Random => ("5v5 SUMMIT RANDOM-ROLE".into(), "random_roles".into()),
        SimMode::Flex => ("5v5 SUMMIT FLEX-ROLE".into(), "flex_roles".into()),
        SimMode::Positional => ("5v5 SUMMIT POSITIONAL".into(), "positional".into()),
        SimMode::Rush => ("4v4 SNOWDRIFT CLASH".into(), "rush_4v4".into()),
        SimMode::Yuletide => ("4v4 SNOWDRIFT YULETIDE".into(), "yuletide_4v4".into()),
        SimMode::Short => ("3v3 SNOWDRIFT SHOWDOWN".into(), "short_3v3".into()),
        SimMode::Showdown(n) => (format!("{n}v{n} SNOWDRIFT SHOWDOWN"), format!("showdown_{n}v{n}")),
        SimMode::Train => ("5v5 CROWN TRAIN".into(), "crown_train_5v5".into()),
        SimMode::Duel => ("1v1 CROWN DUEL".into(), "duel_1v1".into()),
        SimMode::DuelRoles => ("1v1 CROWN DUEL (ROLE-MATCHED)".into(), "duel_roles_1v1".into()),
    };
    eprintln!(
        "Running {} {} matches ({} side-swapped pairs) on {} threads (seed={})...",
        total_matches, mode_upper, pairs, threads, seed
    );

    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                if idx >= total_matches {
                    break;
                }
                let res = simulate_match(&schedule[idx], mode, max_mins * 60.0);
                results.lock().unwrap().push(res);
            });
        }
    });

    let all_results = results.into_inner().unwrap();
    let mut accs: Vec<ChampAcc> = (0..CHAMPIONS.len())
        .map(|id| {
            let pos = if mode == SimMode::Flex {
                pet_arena::champion_positions(id)[1]
            } else {
                primary_position(id)
            };
            ChampAcc {
                id,
                name: CHAMPIONS[id].to_string(),
                class: CHAMPION_STATS[id].class.name().to_string(),
                position: POS_NAMES[pos].to_string(),
                ..Default::default()
            }
        })
        .collect();

    let mut item_games = vec![0u32; ITEMS.len()];
    let mut item_wins = vec![0u32; ITEMS.len()];
    let mut total_champ_games = 0u32;

    let mut blue_wins = 0usize;
    let mut total_secs = 0.0f64;
    for (winner, secs, champs) in &all_results {
        total_secs += *secs as f64;
        if *winner == Some(0) {
            blue_wins += 1;
        }
        for c in champs {
            total_champ_games += 1;
            let a = &mut accs[c.champion % CHAMPIONS.len()];
            a.games += 1;
            let won = *winner == Some(c.team);
            if won {
                a.wins += 1;
            }
            let mut seen_item = [false; 64];
            for &slot in &c.items {
                if slot > 0 {
                    let idx = usize::from(slot) - 1;
                    if idx < ITEMS.len() && !seen_item[idx] {
                        seen_item[idx] = true;
                        item_games[idx] += 1;
                        if won {
                            item_wins[idx] += 1;
                        }
                    }
                }
            }
            a.kills += c.takedowns.max(0) as u64;
            a.deaths += c.deaths as u64;
            a.assists += c.assists as u64;
            a.damage_dealt += c.tally[0] as f64;
            a.damage_taken += c.tally[1] as f64;
            a.structure_damage += c.tally[2] as f64;
            a.mended += c.mended as f64;
            a.last_hits += c.last_hits as u64;
            a.gold += c.earned as u64;
            a.total_seconds += *secs as f64;
            a.level_sum += c.level as u64;
        }
    }

    let items: Vec<ItemSummary> = ITEMS
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s.tier, ItemTier::Finished | ItemTier::Boots))
        .map(|(id, spec)| {
            let g = item_games[id];
            let w = item_wins[id];
            ItemSummary {
                id,
                name: spec.name.to_string(),
                class: spec.class.to_string(),
                cost: spec.cost,
                stat_eff_pct: stat_value(&spec.stats) as f64 / f64::from(spec.cost).max(1.0) * 100.0,
                games: g,
                wins: w,
                win_rate: if g > 0 { w as f64 / g as f64 } else { 0.0 },
                pick_rate: g as f64 / total_champ_games.max(1) as f64,
            }
        })
        .collect();

    let champions: Vec<ChampSummary> = accs
        .into_iter()
        .map(|a| {
            let g = a.games.max(1) as f64;
            let mins = (a.total_seconds / 60.0).max(0.1);
            let avg_k = a.kills as f64 / g;
            let avg_d = a.deaths as f64 / g;
            let avg_a = a.assists as f64 / g;
            ChampSummary {
                id: a.id,
                name: a.name,
                class: a.class,
                position: a.position,
                games: a.games,
                wins: a.wins,
                win_rate: a.wins as f64 / g,
                avg_kills: avg_k,
                avg_deaths: avg_d,
                avg_assists: avg_a,
                kda: (avg_k + avg_a) / avg_d.max(1.0),
                dpm: a.damage_dealt / mins,
                taken_pm: a.damage_taken / mins,
                mended_pm: a.mended / mins,
                struct_dmg: a.structure_damage / g,
                cs_pm: a.last_hits as f64 / mins,
                gold_pm: a.gold as f64 / mins,
                avg_level: a.level_sum as f64 / g,
            }
        })
        .collect();

    let item_probes = run_item_probes();
    let assassin_probes = run_assassin_probes();
    let support_probes = run_support_probes();
    let carry_probes = run_carry_probes();
    let top_waveclear_probes = run_top_waveclear_probes();
    let offbuild_probes = run_offbuild_probes();

    let report = BalanceReport {
        mode: mode_code.to_string(),
        round_seed: seed,
        matches_run: total_matches,
        avg_match_minutes: (total_secs / total_matches.max(1) as f64) / 60.0,
        blue_win_rate: blue_wins as f64 / total_matches.max(1) as f64,
        elapsed_seconds: start.elapsed().as_secs_f64(),
        champions,
        items,
        item_probes,
        assassin_probes,
        support_probes,
        carry_probes,
        top_waveclear_probes,
        offbuild_probes,
    };

    if let Some(path) = json_out {
        if let Some(parent) = std::path::Path::new(&path).parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&path, serde_json::to_string_pretty(&report).unwrap()).unwrap();
    }

    // Print clean summary
    println!(
        "=== {} BALANCE REPORT (seed={}, matches={}, avg={:.1}m, blueWR={:.1}%, wall={:.1}s) ===",
        mode_upper,
        report.round_seed,
        report.matches_run,
        report.avg_match_minutes,
        report.blue_win_rate * 100.0,
        report.elapsed_seconds
    );
    for &pos_name in &POS_NAMES {
        println!("\n--- POSITION: {} ---", pos_name.to_uppercase());
        println!(
            "{:<3} {:<13} {:<10} {:>4} {:>6} {:>5} {:>7} {:>7} {:>6} {:>6}",
            "ID", "Champion", "Class", "G", "WR%", "KDA", "DPM", "MendPM", "CS/m", "StrDmg"
        );
        let mut list: Vec<&ChampSummary> = report
            .champions
            .iter()
            .filter(|c| c.position == pos_name)
            .collect();
        list.sort_by(|a, b| b.win_rate.total_cmp(&a.win_rate));
        for c in list {
            let flag = if c.win_rate >= 0.58 {
                " [OP!]"
            } else if c.win_rate <= 0.42 {
                " [WEAK!]"
            } else {
                ""
            };
            println!(
                "{:<3} {:<13} {:<10} {:>4} {:>5.1}% {:>5.2} {:>7.0} {:>7.0} {:>6.1} {:>6.0}{}",
                c.id,
                c.name,
                c.class,
                c.games,
                c.win_rate * 100.0,
                c.kda,
                c.dpm,
                c.mended_pm,
                c.cs_pm,
                c.struct_dmg,
                flag
            );
        }
    }

    println!("\n--- ROLE PROBE 1: ASSASSIN BURST & DOWNTIME (vs Lv11 Voltkit) ---");
    for p in &report.assassin_probes {
        println!(
            "  #{:02} {:<12} burst3.5s={:>5.1}%  burstDPS={:>5.0}  postDPS={:>5.0}  downtimeRatio={:.2}",
            p.id,
            p.name,
            p.burst_3_5s_share * 100.0,
            p.burst_dps,
            p.post_burst_4s_dps,
            p.downtime_ratio
        );
    }

    println!("\n--- ROLE PROBE 2: SUPPORT SAVE vs ASSASSIN FULL BLAST ---");
    for p in &report.support_probes {
        println!(
            "  #{:02} {:<12} vs Shadepaw: {} (minHP {:.0}%)  |  vs Sleetjaw: {} (minHP {:.0}%)",
            p.support_id,
            p.support_name,
            if p.vs_shadepaw_survived { "SAVED" } else { "DIED " },
            p.vs_shadepaw_carry_hp_pct * 100.0,
            if p.vs_sleetjaw_survived { "SAVED" } else { "DIED " },
            p.vs_sleetjaw_carry_hp_pct * 100.0
        );
    }

    println!("\n--- ROLE PROBE 3: LATE-GAME CARRY DPS (Lv16 4-item vs Thornhide Tank) ---");
    for p in &report.carry_probes {
        println!(
            "  #{:02} {:<12} DPS={:>6.1}  TTK={:>5.2}s",
            p.id, p.name, p.lv16_dps_vs_tank, p.ttk_vs_tank_s
        );
    }

    println!("\n--- ROLE PROBE 4: TOP-LANE WAVECLEAR (Lv6 1-item vs Full Wave) ---");
    for p in &report.top_waveclear_probes {
        println!(
            "  #{:02} {:<12} ({:<10}) clear={:>5.2}s",
            p.id, p.name, p.class, p.clear_seconds
        );
    }

    println!("\n--- ROLE PROBE 5: OFF-BUILD AD/AP SANITY CHECK (Lv16 4-item vs Thornhide) ---");
    let mut flagged = 0usize;
    for p in &report.offbuild_probes {
        if p.ad_op || p.ap_op {
            flagged += 1;
            println!(
                "  #{:02} {:<12} ({:<10}) AD_DPS={:>6.1}{}  AP_DPS={:>6.1}{}",
                p.id,
                p.name,
                p.class,
                p.ad_dps_vs_tank,
                if p.ad_op { " [AD-OP!]" } else { "" },
                p.ap_dps_vs_tank,
                if p.ap_op { " [AP-OP!]" } else { "" }
            );
        }
    }
    if flagged == 0 {
        let top_ad = report.offbuild_probes.iter()
            .filter(|p| p.class != "Carry")
            .max_by(|a, b| a.ad_dps_vs_tank.total_cmp(&b.ad_dps_vs_tank));
        let top_ap = report.offbuild_probes.iter()
            .filter(|p| !matches!(p.class.as_str(), "Caster" | "Control"))
            .max_by(|a, b| a.ap_dps_vs_tank.total_cmp(&b.ap_dps_vs_tank));
        if let Some(a) = top_ad {
            println!("  All 50 off-builds clean! Highest off-build AD: #{} {} ({}) = {:.1} DPS", a.id, a.name, a.class, a.ad_dps_vs_tank);
        }
        if let Some(a) = top_ap {
            println!("  Highest off-build AP: #{} {} ({}) = {:.1} DPS", a.id, a.name, a.class, a.ap_dps_vs_tank);
        }
    }

    println!("\n--- LIVE ITEM PERFORMANCE (Finished + Boots) ---");
    let mut sorted_items: Vec<&ItemSummary> = report.items.iter().collect();
    sorted_items.sort_by(|a, b| b.win_rate.total_cmp(&a.win_rate).then(b.games.cmp(&a.games)));
    for it in sorted_items {
        let flag = if it.games == 0 {
            " [UNUSED]"
        } else if it.games >= 50 && it.win_rate >= 0.54 {
            " [HIGH!]"
        } else if it.games >= 50 && it.win_rate <= 0.46 {
            " [LOW!]"
        } else {
            ""
        };
        println!(
            "  #{:02} {:<19} {:<8} {:>4}g  Eff={:>5.1}%  G={:>5}  Pick={:>4.1}%  WR={:>5.1}%{}",
            it.id,
            it.name,
            it.class,
            it.cost,
            it.stat_eff_pct,
            it.games,
            it.pick_rate * 100.0,
            it.win_rate * 100.0,
            flag
        );
    }

    println!("\n--- ROLE PROBE 6: ALL-33 FINISHED ITEMS COMBAT BENCHMARK ---");
    for cls in ["Attack", "Spell", "Defence", "Support"] {
        println!("  [{}]", cls);
        let mut group: Vec<&ItemCombatProbe> = report.item_probes.iter().filter(|p| p.class == cls).collect();
        group.sort_by(|a, b| b.metric_value.total_cmp(&a.metric_value));
        for p in group {
            println!(
                "    #{:02} {:<19} {:>4}g  Eff={:>5.1}%  {}: {:>6.1}",
                p.id, p.name, p.cost, p.stat_eff_pct, p.metric_label, p.metric_value
            );
        }
    }
}
