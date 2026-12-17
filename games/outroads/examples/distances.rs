//! Prints how far each Port Run town is from the port gate by road, for the
//! `road_km` column in `heist::rules::TOWNS`, and the road refs plate readers
//! can be matched against: `cargo run -p outroads --example distances`.

use std::collections::BTreeSet;
use std::time::Duration;

use outroads::heist::geo::Frame;
use outroads::heist::loader::Loader;
use outroads::heist::rules::{GATE, PORT, TOWNS};

#[tokio::main]
async fn main() {
    let frame = Frame::new(PORT.into());
    let loader = Loader::new(frame);
    let spots: Vec<(f64, f64)> = TOWNS.iter().map(|t| frame.to_world(t.centre.into())).collect();
    let pad = 1500.0;
    let (min_x, max_x) = spots
        .iter()
        .fold((0.0f64, 0.0f64), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
    let (min_z, max_z) = spots
        .iter()
        .fold((0.0f64, 0.0f64), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
    let (ax, az) = frame.tile_at(min_x - pad, min_z - pad);
    let (bx, bz) = frame.tile_at(max_x + pad, max_z + pad);
    for ty in az.min(bz)..=az.max(bz) {
        for tx in ax.min(bx)..=ax.max(bx) {
            loader.want(tx, ty);
        }
    }
    for _ in 0..600 {
        if loader.settled() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let map = loader.map.lock().unwrap();
    println!("{} tiles, {} road segments", map.tiles.len(), map.segs.len());
    for (town, at) in TOWNS.iter().zip(&spots) {
        match map.route(GATE, *at) {
            Some((line, complete)) => {
                let km: f64 = line
                    .windows(2)
                    .map(|w| (w[0].0 - w[1].0).hypot(w[0].1 - w[1].1))
                    .sum::<f64>()
                    / 1000.0;
                let straight = at.0.hypot(at.1) / 1000.0;
                println!(
                    "{:<11} {km:5.1} km by road, {straight:4.1} straight, complete: {complete}",
                    town.name
                );
            }
            None => println!("{:<11} no route", town.name),
        }
    }
    let started = std::time::Instant::now();
    for at in &spots {
        let _ = map.route(GATE, *at);
    }
    println!("a route across the map takes {:.0} ms on average", started.elapsed().as_secs_f64() * 1000.0 / spots.len() as f64);
    let refs: BTreeSet<String> = map
        .named
        .iter()
        .filter(|n| !n.refs.is_empty())
        .map(|n| n.label())
        .collect();
    println!("refs: {}", refs.into_iter().collect::<Vec<_>>().join(" | "));
}
