//! What a run is played for: the cars, colours and values, the towns a
//! contract can name, and the lobby's settings.

use rand::Rng;
use serde::{Deserialize, Serialize};

use super::geo::LatLon;
use super::tuning::{CLOCK_MARGIN, HOT_PACE, LEGAL_PACE, TOWNS_PER_LENGTH, WORK_SECS};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Sedan,
    Suv,
    Hatch,
    Pickup,
    Van,
    Cruiser,
}

impl Class {
    pub const PARKED: [Class; 4] = [Class::Sedan, Class::Suv, Class::Hatch, Class::Pickup];

    pub fn label(self) -> &'static str {
        match self {
            Class::Sedan => "sedan",
            Class::Suv => "SUV",
            Class::Hatch => "hatchback",
            Class::Pickup => "pickup",
            Class::Van => "van",
            Class::Cruiser => "cruiser",
        }
    }

    /// What the buyer pays for one in perfect shape, in-game cash.
    pub fn value(self) -> i64 {
        match self {
            Class::Sedan => 9_000,
            Class::Suv => 14_000,
            Class::Hatch => 7_000,
            Class::Pickup => 12_000,
            Class::Van | Class::Cruiser => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Colour {
    Black,
    Navy,
    Green,
    Grey,
    White,
    Silver,
    Red,
}

impl Colour {
    pub const ALL: [Colour; 7] = [
        Colour::Black,
        Colour::Navy,
        Colour::Green,
        Colour::Grey,
        Colour::White,
        Colour::Silver,
        Colour::Red,
    ];

    pub fn group(self) -> Shade {
        match self {
            Colour::Black | Colour::Navy | Colour::Green | Colour::Grey => Shade::Dark,
            Colour::White | Colour::Silver => Shade::Light,
            Colour::Red => Shade::Red,
        }
    }

    pub fn hex(self) -> &'static str {
        match self {
            Colour::Black => "#1d1f24",
            Colour::Navy => "#1f2f57",
            Colour::Green => "#22402e",
            Colour::Grey => "#4b4f56",
            Colour::White => "#e6e6e2",
            Colour::Silver => "#aeb3b8",
            Colour::Red => "#9c1d1d",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shade {
    Dark,
    Light,
    Red,
}

impl Shade {
    pub fn label(self) -> &'static str {
        match self {
            Shade::Dark => "dark",
            Shade::Light => "light",
            Shade::Red => "red",
        }
    }
}

/// How well a car is looked after: better kept cars pay more and fight back harder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tier(pub u8);

impl Tier {
    pub fn unlocked_chance(self) -> f64 {
        [0.2, 0.1, 0.04][self.0.clamp(1, 3) as usize - 1]
    }
    pub fn alarm_chance(self) -> f64 {
        [0.35, 0.55, 0.8][self.0.clamp(1, 3) as usize - 1]
    }
    pub fn spare_key_chance(self) -> f64 {
        [0.06, 0.03, 0.01][self.0.clamp(1, 3) as usize - 1]
    }
    /// Half the lock ring's sweet spot, radians.
    pub fn lock_window(self) -> f64 {
        [0.42, 0.32, 0.24][self.0.clamp(1, 3) as usize - 1]
    }
    /// Seconds of being in the band it takes to start.
    pub fn ignition_time(self) -> f64 {
        [5.0, 7.0, 9.5][self.0.clamp(1, 3) as usize - 1]
    }
    pub fn band(self) -> f64 {
        [0.16, 0.12, 0.09][self.0.clamp(1, 3) as usize - 1]
    }
    pub fn value_factor(self) -> f64 {
        [1.0, 1.35, 1.8][self.0.clamp(1, 3) as usize - 1]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Town {
    pub name: &'static str,
    pub county: &'static str,
    pub centre: LatLonS,
    pub radius: f64,
    /// More cars left unlocked here, as a gameplay knob.
    pub unlocked_bonus: f64,
    /// Kilometers by road from the port gate, as the game's own routes run.
    pub road_km: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct LatLonS {
    pub lat: f64,
    pub lon: f64,
}

impl From<LatLonS> for LatLon {
    fn from(p: LatLonS) -> LatLon {
        LatLon { lat: p.lat, lon: p.lon }
    }
}

const fn town(
    name: &'static str,
    county: &'static str,
    lat: f64,
    lon: f64,
    radius: f64,
    unlocked_bonus: f64,
    road_km: f64,
) -> Town {
    Town {
        name,
        county,
        centre: LatLonS { lat, lon },
        radius,
        unlocked_bonus,
        road_km,
    }
}

/// Residential towns a drive from the port. Names only; nothing is tied to an address.
pub const TOWNS: &[Town] = &[
    town("Kearny", "Hudson", 40.7685, -74.1450, 900.0, 0.04, 13.1),
    town("Harrison", "Hudson", 40.7465, -74.1560, 600.0, 0.02, 10.3),
    town("Bayonne", "Hudson", 40.6688, -74.1146, 900.0, 0.03, 12.9),
    town("Elizabeth", "Union", 40.6660, -74.2260, 900.0, 0.0, 13.6),
    town("Union", "Union", 40.6985, -74.2610, 900.0, 0.05, 14.6),
    town("Hillside", "Union", 40.6960, -74.2300, 700.0, 0.02, 13.2),
    town("Belleville", "Essex", 40.7930, -74.1600, 800.0, 0.03, 16.9),
    town("Nutley", "Essex", 40.8220, -74.1590, 900.0, 0.06, 20.9),
    town("Bloomfield", "Essex", 40.8070, -74.1890, 900.0, 0.04, 18.3),
];

/// Where crews start and deliver.
pub const PORT: LatLonS = LatLonS {
    lat: 40.6875,
    lon: -74.1500,
};
/// The gate zone, in meters east and south of the port origin.
pub const GATE: (f64, f64) = (0.0, 0.0);
pub const GATE_RADIUS: f64 = 22.0;
/// Precincts cops start from.
pub const PRECINCTS: &[LatLonS] = &[
    LatLonS {
        lat: 40.7350,
        lon: -74.1720,
    },
    LatLonS {
        lat: 40.6990,
        lon: -74.2200,
    },
    LatLonS {
        lat: 40.7600,
        lon: -74.1600,
    },
];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Contract {
    pub class: Class,
    pub shade: Shade,
    pub towns: Vec<usize>,
}

impl Contract {
    /// An order for two towns the run's length can reach.
    pub fn pick(rng: &mut impl Rng, length: Length) -> Contract {
        let class = Class::PARKED[rng.random_range(0..Class::PARKED.len())];
        let shade = [Shade::Dark, Shade::Dark, Shade::Light, Shade::Red][rng.random_range(0..4)];
        let towns = length.towns();
        let first = towns[rng.random_range(0..towns.len())];
        let mut second = towns[rng.random_range(0..towns.len())];
        while second == first {
            second = towns[rng.random_range(0..towns.len())];
        }
        Contract {
            class,
            shade,
            towns: vec![first, second],
        }
    }

    pub fn matches(&self, class: Class, colour: Colour) -> bool {
        class == self.class && colour.group() == self.shade
    }

    /// The clock for this order: enough for the farther of its two towns.
    pub fn minutes(&self) -> u8 {
        self.towns
            .iter()
            .map(|&t| clock_minutes(TOWNS[t].road_km))
            .max()
            .unwrap_or(0)
    }

    pub fn describe(&self) -> String {
        let towns: Vec<&str> = self.towns.iter().map(|&t| TOWNS[t].name).collect();
        format!("{} {}, {}", self.shade.label(), self.class.label(), towns.join(" or "))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

impl Difficulty {
    pub fn ai_cops(self) -> usize {
        match self {
            Difficulty::Easy => 2,
            Difficulty::Normal => 4,
            Difficulty::Hard => 6,
        }
    }
}

/// How far the contract sends the crew, which sets the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Length {
    Short,
    Medium,
    Long,
}

impl Length {
    pub const ALL: [Length; 3] = [Length::Short, Length::Medium, Length::Long];

    /// The nearest band a number of minutes pays for, for hosts whose setup still asks for minutes.
    pub fn from_minutes(minutes: u8) -> Length {
        *Length::ALL
            .iter()
            .min_by_key(|l| (l.minutes() as i32 - minutes as i32).abs())
            .unwrap()
    }

    /// The towns this far out, as indexes into `TOWNS`, nearest first.
    pub fn towns(self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..TOWNS.len()).collect();
        order.sort_by(|a, b| TOWNS[*a].road_km.total_cmp(&TOWNS[*b].road_km));
        let from = Length::ALL.iter().position(|l| *l == self).unwrap_or(0) * TOWNS_PER_LENGTH;
        let to = if self == Length::Long {
            order.len()
        } else {
            from + TOWNS_PER_LENGTH
        };
        order[from..to].to_vec()
    }

    /// The longest clock this length gives: the one for its farthest town.
    pub fn minutes(self) -> u8 {
        self.towns()
            .iter()
            .map(|&t| clock_minutes(TOWNS[t].road_km))
            .max()
            .unwrap_or(0)
    }

    /// The shortest: an order always names two towns, so the second nearest sets it.
    pub fn least_minutes(self) -> u8 {
        self.towns()
            .get(1)
            .map_or(self.minutes(), |&t| clock_minutes(TOWNS[t].road_km))
    }
}

/// The clock for a town this many road kilometers out: driven to at the
/// limit, the work on foot, the drive back flat out, and some slack.
pub fn clock_minutes(road_km: f64) -> u8 {
    let far = road_km * 1000.0;
    ((far / LEGAL_PACE + WORK_SECS + far / HOT_PACE) * CLOCK_MARGIN / 60.0).ceil() as u8
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub max_thieves: u8,
    pub max_cops: u8,
    pub difficulty: Difficulty,
    /// The longest clock `length` gives. A run's own clock comes from its order.
    pub minutes: u8,
    #[serde(default)]
    pub length: Option<Length>,
    /// Whether players get a suggested route to their target. Off makes the run harder.
    #[serde(default = "on")]
    pub route: bool,
}

fn on() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            max_thieves: 4,
            max_cops: 6,
            difficulty: Difficulty::Normal,
            minutes: Length::Medium.minutes(),
            length: Some(Length::Medium),
            route: true,
        }
    }
}

impl Settings {
    pub fn checked(self) -> Settings {
        Settings {
            max_thieves: self.max_thieves.clamp(1, 4),
            max_cops: self.max_cops.min(6),
            difficulty: self.difficulty,
            minutes: self.length().minutes(),
            length: Some(self.length()),
            route: self.route,
        }
    }

    /// The length asked for. A setup that names one sends its minutes with
    /// it; minutes that do not match came from a slider, and are read as the nearest length.
    pub fn length(&self) -> Length {
        match self.length {
            Some(length) if length.minutes() == self.minutes => length,
            _ => Length::from_minutes(self.minutes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn contracts_name_two_towns_and_match_by_class_and_shade() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(3);
        for i in 0..60 {
            let length = Length::ALL[i % 3];
            let c = Contract::pick(&mut rng, length);
            assert_ne!(c.towns[0], c.towns[1]);
            assert!(
                c.towns.iter().all(|t| length.towns().contains(t)),
                "{length:?} {:?}",
                c.towns
            );
            let colour = Colour::ALL.iter().copied().find(|col| col.group() == c.shade).unwrap();
            assert!(c.matches(c.class, colour));
            assert!(!c.matches(Class::Van, colour));
        }
        let c = Contract {
            class: Class::Suv,
            shade: Shade::Dark,
            towns: vec![0, 4],
        };
        assert_eq!(c.describe(), "dark SUV, Kearny or Union");
    }

    #[test]
    fn settings_stay_in_range() {
        let s = Settings {
            max_thieves: 9,
            max_cops: 20,
            difficulty: Difficulty::Hard,
            minutes: 3,
            length: None,
            route: false,
        }
        .checked();
        assert_eq!((s.max_thieves, s.max_cops), (4, 6));
        assert_eq!((s.length, s.minutes), (Some(Length::Short), Length::Short.minutes()));
    }

    #[test]
    fn every_length_has_towns_to_choose_from_and_a_clock_that_covers_its_farthest() {
        let mut seen = std::collections::BTreeSet::new();
        for length in Length::ALL {
            let towns = length.towns();
            assert!(towns.len() >= TOWNS_PER_LENGTH, "{length:?} needs towns to draw from");
            seen.extend(towns.iter().copied());
            let far = towns.iter().map(|&t| TOWNS[t].road_km).fold(0.0, f64::max) * 1000.0;
            let needed = far / LEGAL_PACE + WORK_SECS + far / HOT_PACE;
            assert!(length.minutes() as f64 * 60.0 >= needed, "{length:?}");
            assert!(length.least_minutes() <= length.minutes());
        }
        let near = Contract {
            class: Class::Suv,
            shade: Shade::Dark,
            towns: vec![1, 2],
        };
        assert_eq!(
            near.minutes(),
            clock_minutes(TOWNS[2].road_km),
            "the farther town sets an order's clock"
        );
        assert!(near.minutes() >= Length::Short.least_minutes() && near.minutes() <= Length::Short.minutes());
        assert_eq!(seen.len(), TOWNS.len(), "every town can come up");
        assert!(
            Length::Short.minutes() < Length::Medium.minutes() && Length::Medium.minutes() < Length::Long.minutes()
        );
    }

    #[test]
    fn a_length_wins_when_its_minutes_come_with_it_and_a_bare_slider_picks_the_nearest() {
        let ask = |length, minutes| {
            Settings {
                length,
                minutes,
                ..Settings::default()
            }
            .checked()
            .length
        };
        assert_eq!(ask(Some(Length::Long), Length::Long.minutes()), Some(Length::Long));
        assert_eq!(ask(None, 10), Some(Length::Short));
        assert_eq!(ask(None, 30), Some(Length::from_minutes(30)));
        // An older setup screen echoes the length it was sent and moves only the minutes.
        assert_eq!(ask(Some(Length::Long), Length::Short.minutes()), Some(Length::Short));
    }
}
