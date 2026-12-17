//! Bot games of Landlord, to judge a card mix before it ships.
//!
//!   cargo run -p party --example landlord_balance [games per table size]
//!
//! For each table size it prints how long games run, who wins by seat, how
//! often the deck is reshuffled, what each kind of card was used for and
//! which play finished the game.

use std::collections::BTreeMap;

use party::landlord::{Kind, Landlord, MAX_PLAYERS, MIN_PLAYERS, card};

/// The room lets a bot act every three quarters of a second.
const SECONDS_PER_BOT_MOVE: f32 = 0.75;
const MOVE_CAP: usize = 6000;

fn kind_name(kind: &Kind) -> String {
    serde_json::to_value(kind).unwrap()["kind"]
        .as_str()
        .unwrap_or("?")
        .to_string()
}

fn percentile(sorted: &[u32], share: f32) -> u32 {
    sorted[((sorted.len() - 1) as f32 * share).round() as usize]
}

fn main() {
    let games: u64 = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(1000);
    for players in MIN_PLAYERS..=MAX_PLAYERS {
        let mut rounds = Vec::new();
        let mut turns = Vec::new();
        let mut moves = Vec::new();
        let mut wins = vec![0u32; players];
        let mut stalled = 0;
        let mut reshuffled = 0;
        let mut played: BTreeMap<String, u32> = BTreeMap::new();
        let mut banked: BTreeMap<String, u32> = BTreeMap::new();
        let mut finishers: BTreeMap<String, u32> = BTreeMap::new();
        for seed in 0..games {
            let mut game = Landlord::new(players, 1000 + seed);
            let mut count = 0;
            while game.winner().is_none() && count < MOVE_CAP {
                game.bot_act();
                count += 1;
            }
            let Some(winner) = game.winner() else {
                stalled += 1;
                continue;
            };
            wins[winner as usize] += 1;
            rounds.push(game.round);
            moves.push(count as u32);
            turns.push(game.log.iter().filter(|e| e["type"] == "turn").count() as u32);
            if game.reshuffles > 0 {
                reshuffled += 1;
            }
            for entry in &game.log {
                let kind = entry["card"]
                    .as_u64()
                    .map(|id| kind_name(&card(id as u8).kind));
                let what = entry["type"].as_str().unwrap_or("");
                match what {
                    "bank" => *banked.entry(kind.unwrap_or_default()).or_default() += 1,
                    "place" => *played.entry(kind.unwrap_or_default()).or_default() += 1,
                    "rent" => {
                        let name = if entry["everyone"] == true {
                            "rent (everyone)"
                        } else {
                            "rent (one rival)"
                        };
                        *played.entry(name.into()).or_default() += 1;
                        if entry["double"] == true {
                            *played.entry("rent_hike".into()).or_default() += 1;
                        }
                    }
                    "build" => {
                        let name = if entry["tower"] == true {
                            "tower"
                        } else {
                            "renovation"
                        };
                        *played.entry(name.into()).or_default() += 1;
                    }
                    "payday" | "repo" | "fundraiser" | "backroom" | "trade" | "takeover"
                    | "lawyer" => {
                        *played.entry(what.into()).or_default() += 1;
                    }
                    _ => {}
                }
            }
            let last = game
                .log
                .iter()
                .rposition(|e| e["type"] != "over" && e["type"] != "turn");
            let mut how = last
                .map(|i| game.log[i]["type"].as_str().unwrap_or("?").to_string())
                .unwrap_or_default();
            if how == "paid" {
                // Deeds handed over for a debt finished it; name the card that raised the debt.
                let charge = game.log[..last.unwrap()].iter().rev().find(|e| {
                    ["rent", "fundraiser", "repo"].contains(&e["type"].as_str().unwrap_or(""))
                });
                let cause = match charge {
                    Some(e) if e["type"] == "rent" && e["everyone"] == true => "rent on everyone",
                    Some(e) if e["type"] == "rent" => "rent on one rival",
                    Some(e) => e["type"].as_str().unwrap_or("?"),
                    None => "?",
                };
                how = format!("deeds paid for {cause}");
            }
            *finishers.entry(how).or_default() += 1;
        }
        let done = rounds.len().max(1) as f32;
        rounds.sort_unstable();
        turns.sort_unstable();
        moves.sort_unstable();
        let mean = |v: &[u32]| v.iter().sum::<u32>() as f32 / v.len().max(1) as f32;
        println!("\n== {players} players, {games} games");
        println!(
            "finished {:.1}%  stalled {stalled}  deck reshuffled in {:.1}% of games",
            100.0 * done / games as f32,
            100.0 * reshuffled as f32 / done
        );
        println!(
            "rounds mean {:.1} median {} p90 {}   turns mean {:.1}   bot moves mean {:.0}   minutes at bot pace mean {:.1} p90 {:.1}",
            mean(&rounds),
            percentile(&rounds, 0.5),
            percentile(&rounds, 0.9),
            mean(&turns),
            mean(&moves),
            mean(&moves) * SECONDS_PER_BOT_MOVE / 60.0,
            percentile(&moves, 0.9) as f32 * SECONDS_PER_BOT_MOVE / 60.0,
        );
        println!(
            "wins by seat: {}",
            wins.iter()
                .enumerate()
                .map(|(seat, n)| format!("seat {seat} {:.1}%", 100.0 * *n as f32 / done))
                .collect::<Vec<_>>()
                .join("  ")
        );
        let mut kinds: Vec<&String> = played.keys().chain(banked.keys()).collect();
        kinds.sort();
        kinds.dedup();
        println!("per game, played / banked:");
        for kind in kinds {
            println!(
                "  {kind:<14} {:>5.2} / {:>5.2}",
                *played.get(kind).unwrap_or(&0) as f32 / done,
                *banked.get(kind).unwrap_or(&0) as f32 / done
            );
        }
        println!(
            "finishing play: {}",
            finishers
                .iter()
                .map(|(how, n)| format!("{how} {:.1}%", 100.0 * *n as f32 / done))
                .collect::<Vec<_>>()
                .join("  ")
        );
    }
}
