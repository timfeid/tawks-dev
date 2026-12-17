//! The North America map: 26 real cities and 57 playable routes in six card
//! colors. Geographic coordinates are projected by the client.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackColor {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
    /// A grey route takes any one color.
    Any,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct City {
    pub id: &'static str,
    pub name: &'static str,
    pub longitude: f32,
    pub latitude: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Route {
    pub id: u16,
    pub from: &'static str,
    pub to: &'static str,
    pub length: u8,
    pub color: TrackColor,
    /// Routes sharing a `twin` are parallel tracks between the same cities.
    pub twin: Option<u16>,
}

/// Long routes pay far more per car than short ones, so saving up for one is
/// worth the risk of someone taking it first.
pub fn route_points(length: u8) -> u16 {
    match length {
        1 => 1,
        2 => 2,
        3 => 4,
        4 => 7,
        5 => 11,
        6 => 17,
        _ => 0,
    }
}

const fn place(id: &'static str, name: &'static str, longitude: f32, latitude: f32) -> City {
    City {
        id,
        name,
        longitude,
        latitude,
    }
}

pub const CITIES: &[City] = &[
    place("northgate", "Minneapolis", -93.2650, 44.9778),
    place("frostmere", "Seattle", -122.3321, 47.6062),
    place("kestrel_bay", "Boston", -71.0589, 42.3601),
    place("ashford", "Billings", -108.5007, 45.7833),
    place("glassmoor", "Chicago", -87.6298, 41.8781),
    place("westwick", "Portland", -122.6765, 45.5231),
    place("harrowdale", "Omaha", -95.9345, 41.2565),
    place("ironvale", "New York", -74.0060, 40.7128),
    place("brightwater", "Salt Lake City", -111.8910, 40.7608),
    place("oakridge", "Denver", -104.9903, 39.7392),
    place("thornfield", "Kansas City", -94.5786, 39.0997),
    place("ravenmoor", "Pittsburgh", -79.9959, 40.4406),
    place("saltmarsh", "San Francisco", -122.4194, 37.7749),
    place("millbrook", "Albuquerque", -106.6504, 35.0844),
    place("vantage", "Oklahoma City", -97.5164, 35.4676),
    place("cinderport", "Washington", -77.0369, 38.9072),
    place("larkspur", "Memphis", -90.0490, 35.1495),
    place("dunmere", "Los Angeles", -118.2437, 34.0522),
    place("fairhollow", "Dallas", -96.7970, 32.7767),
    place("quarry_hill", "New Orleans", -90.0715, 29.9511),
    place("umberly", "Atlanta", -84.3880, 33.7490),
    place("elmshore", "San Diego", -117.1611, 32.7157),
    place("pinecrest", "Phoenix", -112.0740, 33.4484),
    place("yarrow", "San Antonio", -98.4936, 29.4241),
    place("juniper_cross", "Houston", -95.3698, 29.7604),
    place("zephyr_point", "Miami", -80.1918, 25.7617),
];

const fn route(
    id: u16,
    from: &'static str,
    to: &'static str,
    length: u8,
    color: TrackColor,
    twin: Option<u16>,
) -> Route {
    Route {
        id,
        from,
        to,
        length,
        color,
        twin,
    }
}

use TrackColor::*;

pub const ROUTES: &[Route] = &[
    route(1, "northgate", "frostmere", 4, Blue, None),
    route(3, "northgate", "ashford", 2, Any, Some(4)),
    route(4, "northgate", "ashford", 2, Any, Some(3)),
    route(5, "northgate", "glassmoor", 2, Yellow, None),
    route(6, "northgate", "harrowdale", 2, Green, None),
    route(7, "frostmere", "westwick", 2, Any, None),
    route(8, "frostmere", "ashford", 3, Orange, None),
    route(9, "kestrel_bay", "glassmoor", 3, Purple, None),
    route(10, "kestrel_bay", "ironvale", 2, Any, None),
    route(11, "ashford", "westwick", 4, Blue, None),
    route(12, "ashford", "harrowdale", 2, Red, None),
    route(13, "ashford", "brightwater", 2, Green, Some(14)),
    route(14, "ashford", "brightwater", 2, Purple, Some(13)),
    route(15, "glassmoor", "harrowdale", 2, Any, None),
    route(16, "glassmoor", "ravenmoor", 2, Orange, None),
    route(18, "westwick", "saltmarsh", 2, Any, None),
    route(19, "westwick", "brightwater", 2, Yellow, None),
    route(20, "harrowdale", "oakridge", 2, Any, None),
    route(21, "harrowdale", "thornfield", 2, Blue, None),
    route(22, "ironvale", "ravenmoor", 2, Green, None),
    route(23, "ironvale", "cinderport", 2, Blue, None),
    route(24, "brightwater", "oakridge", 2, Any, None),
    route(25, "brightwater", "saltmarsh", 3, Red, None),
    route(26, "brightwater", "millbrook", 2, Orange, None),
    route(27, "oakridge", "thornfield", 3, Any, None),
    route(28, "oakridge", "vantage", 2, Orange, None),
    route(29, "oakridge", "millbrook", 2, Purple, None),
    route(30, "thornfield", "ravenmoor", 3, Yellow, None),
    route(31, "thornfield", "vantage", 2, Green, None),
    route(32, "thornfield", "larkspur", 2, Red, None),
    route(33, "ravenmoor", "larkspur", 2, Blue, None),
    route(34, "ravenmoor", "cinderport", 3, Any, None),
    route(35, "saltmarsh", "dunmere", 3, Orange, None),
    route(36, "millbrook", "dunmere", 2, Any, None),
    route(37, "millbrook", "fairhollow", 2, Blue, None),
    route(38, "vantage", "fairhollow", 2, Purple, None),
    route(39, "vantage", "larkspur", 3, Any, None),
    route(40, "vantage", "quarry_hill", 2, Any, None),
    route(41, "cinderport", "umberly", 2, Purple, None),
    route(42, "larkspur", "quarry_hill", 2, Green, None),
    route(43, "larkspur", "umberly", 2, Orange, None),
    route(44, "dunmere", "elmshore", 2, Yellow, None),
    route(45, "dunmere", "pinecrest", 2, Red, None),
    route(46, "fairhollow", "pinecrest", 3, Green, None),
    route(47, "fairhollow", "yarrow", 2, Any, None),
    route(48, "fairhollow", "quarry_hill", 3, Yellow, None),
    route(49, "quarry_hill", "yarrow", 2, Blue, None),
    route(50, "quarry_hill", "juniper_cross", 2, Any, None),
    route(51, "quarry_hill", "umberly", 4, Red, None),
    route(52, "umberly", "zephyr_point", 3, Green, None),
    route(53, "elmshore", "pinecrest", 3, Orange, None),
    route(54, "pinecrest", "yarrow", 3, Purple, None),
    route(55, "yarrow", "juniper_cross", 3, Orange, None),
    route(56, "juniper_cross", "zephyr_point", 4, Purple, None),
    route(57, "frostmere", "brightwater", 6, Green, None),
    route(59, "saltmarsh", "elmshore", 5, Blue, None),
    route(60, "cinderport", "zephyr_point", 6, Yellow, None),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub id: u16,
    pub from: String,
    pub to: String,
    pub points: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketTier {
    Short,
    Medium,
    Long,
}

impl Ticket {
    pub fn tier(&self) -> TicketTier {
        match self.points {
            0..=5 => TicketTier::Short,
            6..=8 => TicketTier::Medium,
            _ => TicketTier::Long,
        }
    }
}

/// The board grows with the table. Two players share the East as far as
/// Omaha and Houston, a third opens the plains to Denver, a fourth the
/// mountain cities, and only five play to the Pacific. At every size the cars
/// at the table cover about two thirds or more of the track in play.
pub fn west_edge(seats: usize) -> f32 {
    match seats {
        0..=2 => -96.0,
        3 => -105.5,
        4 => -113.0,
        _ => -180.0,
    }
}

pub fn city_in_play(id: &str, seats: usize) -> bool {
    city(id)
        .map(|c| c.longitude > west_edge(seats))
        .unwrap_or(false)
}

pub fn route_in_play(route: &Route, seats: usize) -> bool {
    city_in_play(route.from, seats) && city_in_play(route.to, seats)
}

pub fn city(id: &str) -> Option<&'static City> {
    CITIES.iter().find(|c| c.id == id)
}

pub fn route_by_id(id: u16) -> Option<&'static Route> {
    ROUTES.iter().find(|r| r.id == id)
}

/// Shortest track length between two cities on the board a table size plays
/// on, used to price tickets.
pub fn shortest_length(from: &str, to: &str, seats: usize) -> Option<u32> {
    let mut best: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
    let mut heap = std::collections::BinaryHeap::new();
    best.insert(from, 0);
    heap.push(std::cmp::Reverse((0u32, from)));
    while let Some(std::cmp::Reverse((dist, at))) = heap.pop() {
        if at == to {
            return Some(dist);
        }
        if best.get(at).copied().unwrap_or(u32::MAX) < dist {
            continue;
        }
        for r in ROUTES.iter().filter(|r| route_in_play(r, seats)) {
            let next = if r.from == at {
                r.to
            } else if r.to == at {
                r.from
            } else {
                continue;
            };
            let nd = dist + r.length as u32;
            if nd < best.get(next).copied().unwrap_or(u32::MAX) {
                best.insert(next, nd);
                heap.push(std::cmp::Reverse((nd, next)));
            }
        }
    }
    None
}

/// The ticket deck for a table size: every pair of cities in play that is a
/// real trip (at least four cars apart and not one route), worth the shortest
/// track length between them on that board.
pub fn tickets_for(seats: usize) -> Vec<Ticket> {
    let mut out = Vec::new();
    for (i, a) in CITIES.iter().enumerate() {
        for (j, b) in CITIES.iter().enumerate().skip(i + 1) {
            if !city_in_play(a.id, seats) || !city_in_play(b.id, seats) {
                continue;
            }
            let neighbors = ROUTES
                .iter()
                .any(|r| (r.from == a.id && r.to == b.id) || (r.from == b.id && r.to == a.id));
            let Some(length) = shortest_length(a.id, b.id, seats) else {
                continue;
            };
            if neighbors || length < 4 {
                continue;
            }
            out.push(Ticket {
                id: (i * CITIES.len() + j) as u16,
                from: a.id.to_string(),
                to: b.id.to_string(),
                points: length as u16,
            });
        }
    }
    out
}
