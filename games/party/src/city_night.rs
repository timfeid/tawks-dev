//! What a night adds around the job loop: the host's rule options, the
//! crew's code sheet, the deal a jailed robber can take, who a prisoner
//! watches, the lookout post, lights-out sight, hot loot, and the record
//! the night-end summary is told from.
use super::*;

/// The host's optional rules for a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    KeepSides,
    Blackout,
    HotLoot,
    QuickHeist,
    ProximityVoice,
    GetawayDriver,
    ClassicMap,
    LargeMap,
}

impl CityConfig {
    pub fn set_rule(&mut self, rule: Rule, on: bool) {
        match rule {
            Rule::KeepSides => self.keep_sides = on,
            Rule::Blackout => self.blackout = on,
            Rule::HotLoot => self.hot_loot = on,
            Rule::QuickHeist => self.quick = on,
            Rule::ProximityVoice => self.proximity_voice = on,
            Rule::GetawayDriver => self.getaway = on,
            Rule::ClassicMap => {
                self.classic_map = on;
                if on {
                    self.large_map = false;
                }
            }
            Rule::LargeMap => {
                self.large_map = on;
                if on {
                    self.classic_map = false;
                }
            }
        }
    }
}

/// A quick heist is one job against a short clock.
pub const QUICK_SECONDS: f32 = 180.;
/// How far police see in a blackout, outside a patrol car's headlights.
pub const BLACKOUT_SIGHT: f32 = 10.;
const HEADLIGHT_RANGE: f32 = 25.;
const HEADLIGHT_HALF_ANGLE: f32 = 0.45;
/// How long a deal shows police where the crew is.
pub const TIP_SECONDS: f32 = 6.;
/// A bag held this long by one robber flashes where it is.
pub const HOT_SECONDS: f32 = 8.;
/// How long that flash stays on the police compass.
pub const HOT_FLASH_SECONDS: f32 = 2.;
const HOT_CATCH_RANGE: f32 = 1.3;
/// The lookout's corner, on the pavement by the bank (classic coordinates for tests).
#[cfg(test)]
pub const LOOKOUT: (f32, f32) = (13.4, 36.6);
const LOOKOUT_RANGE: f32 = 2.2;
const LOOKOUT_EARSHOT: f32 = 60.;

const WORDS: [&str; 16] = [
    "pizza", "laundry", "grandma", "karaoke", "dentist", "bingo", "picnic", "goldfish", "trombone",
    "waffles", "yoga", "haircut", "bowling", "sandwich", "umbrella", "pancake",
];
const RUDE_WORDS: [&str; 16] = [
    "butt", "fart", "booger", "wedgie", "toilet", "hangover", "armpit", "burp", "snot", "undies",
    "puke", "pimple", "belch", "toenail", "earwax", "dandruff",
];

/// One line of the crew's code sheet: a silly word standing for a place.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct CodeLine {
    pub place: &'static str,
    pub word: &'static str,
    pub x: f32,
    pub z: f32,
}

/// Something that happened this night, for the summary.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct StoryLine {
    /// Seconds into the night.
    pub at: f32,
    pub key: &'static str,
    pub seat: Option<u8>,
}

/// An end-of-night award: who did the most of something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Highlight {
    pub key: &'static str,
    pub seat: u8,
    pub count: u32,
}

/// What each seat did this night.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Deeds {
    pub seat: u8,
    pub rams: u32,
    pub tackles: u32,
    pub jailings: u32,
    pub fumbles: u32,
    pub slips: u32,
    pub rescues: u32,
    pub delivered: u32,
    pub deals: u32,
    pub jailed: u32,
    pub carried: f32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Flash {
    pub at: (f32, f32),
    pub until: f32,
}

impl CityGame {
    pub(super) fn night_seconds(&self) -> f32 {
        if self.config.quick {
            QUICK_SECONDS
        } else {
            NIGHT_SECONDS
        }
    }
    /// Six places, six words, fixed for the night.
    pub(super) fn write_code_sheet(&mut self) {
        let words = if self.config.rude_words {
            &RUDE_WORDS
        } else {
            &WORDS
        };
        let mut order: Vec<usize> = (0..words.len()).collect();
        for i in (1..order.len()).rev() {
            let j = (self.roll(211, i as u8, 0.) * (i + 1) as f32) as usize;
            order.swap(i, j.min(i));
        }
        let places = self
            .map
            .garages
            .iter()
            .map(|g| (g.id, g.van))
            .chain([("bank", self.bank_spot()), ("jail", self.jail_spot())]);
        self.code_sheet = places
            .zip(order)
            .map(|((place, at), word)| CodeLine {
                place,
                word: words[word],
                x: at.0,
                z: at.1,
            })
            .collect();
    }
    /// The first night of a session goes easy on the checks; from the
    /// third on they play at the format's full tuning.
    pub(super) fn check_difficulty(&self) -> f32 {
        let ease = match (self.config.jobs, self.round) {
            (0..=1, _) => 1.,
            (_, 1) => 0.8,
            (_, 2) => 0.9,
            _ => 1.,
        };
        self.tuning.check_difficulty * ease
    }
    pub(super) fn dial_numbers(&self) -> u8 {
        if self.config.jobs > 1 && self.round == 1 {
            self.tuning.dial_numbers.min(2)
        } else {
            self.tuning.dial_numbers
        }
    }
    /// A quick heist opens with the power already cut.
    pub(super) fn open_quick(&mut self) {
        if !self.config.quick {
            return;
        }
        self.job = Job::Vault;
        self.power = QUICK_SECONDS * 2.;
        self.cameras = QUICK_SECONDS * 2.;
        self.switch = 1.;
        if let Some(job) = self.jobs.last_mut() {
            job.reach(stats::Phase::Vault);
        }
    }
    pub(super) fn deeds(&mut self, seat: u8) -> &mut Deeds {
        if let Some(index) = self.deeds.iter().position(|d| d.seat == seat) {
            return &mut self.deeds[index];
        }
        self.deeds.push(Deeds {
            seat,
            ..Default::default()
        });
        self.deeds.last_mut().unwrap()
    }
    pub(super) fn story(&mut self, key: &'static str, seat: Option<u8>) {
        let at = (self.time - 3.).max(0.);
        self.story.push(StoryLine { at, key, seat });
    }
    /// The most of each thing, up to three awards, most striking first.
    pub(super) fn highlights(&self) -> Vec<Highlight> {
        let pick = |key: &'static str, floor: u32, of: fn(&Deeds) -> u32| {
            self.deeds
                .iter()
                .map(|d| (d.seat, of(d)))
                .filter(|(_, count)| *count >= floor)
                .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
                .map(|(seat, count)| Highlight { key, seat, count })
        };
        let mut awards: Vec<Highlight> = [
            pick("talked", 1, |d| d.deals),
            pick("road_hazard", 2, |d| d.rams),
            pick("butterfingers", 3, |d| d.fumbles),
            pick("slippery", 1, |d| d.slips),
            pick("locksmith", 1, |d| d.rescues),
            pick("bag_runner", 1, |d| d.delivered),
            pick("long_arm", 2, |d| d.jailings),
            pick("regular", 2, |d| d.jailed),
            pick("mule", 20, |d| d.carried as u32),
        ]
        .into_iter()
        .flatten()
        .collect();
        awards.truncate(3);
        awards
    }

    /// Flashes a hot bag at a spot, so the officers' view of it can be reviewed.
    #[cfg(any(test, feature = "qa"))]
    pub fn qa_flash(&mut self, at: (f32, f32)) {
        self.flashes.push(Flash { at, until: self.time + 6. });
    }

    /// Puts the street lamps out as a cut power line does under the blackout
    /// rule, so a dark street can be reviewed.
    #[cfg(any(test, feature = "qa"))]
    pub fn qa_blackout(&mut self) {
        self.config.blackout = true;
        self.power = self.power.max(30.);
    }

    /// Ends the night at once with a believable record behind it, so the
    /// night-end screen can be reviewed without playing six minutes.
    #[cfg(any(test, feature = "qa"))]
    pub fn qa_end_night(&mut self) {
        let police: Vec<u8> = self.actors.iter().filter(|a| a.side == Side::Police).map(|a| a.seat).collect();
        let crew: Vec<u8> = self.actors.iter().filter(|a| a.side == Side::Crew).map(|a| a.seat).collect();
        self.time = self.time.max(240.);
        if let Some(&cop) = police.first() {
            let d = self.deeds(cop);
            (d.rams, d.tackles, d.jailings) = (4, 2, 3);
        }
        for (i, &seat) in crew.iter().enumerate() {
            let d = self.deeds(seat);
            match i {
                0 => (d.fumbles, d.delivered, d.carried) = (5, 1, 41.),
                1 => (d.slips, d.jailed, d.deals) = (2, 2, 1),
                _ => (d.rescues, d.jailed) = (1, 1),
            }
        }
        let lines: [(f32, &'static str, Option<u8>); 6] = [
            (48., "bag_delivered", crew.first().copied()),
            (95., "jailed", crew.get(1).copied()),
            (121., "jailbreak", crew.get(2).or(crew.first()).copied()),
            (166., "jailed", crew.get(1).copied()),
            (171., "talked", crew.get(1).copied()),
            (214., "bag_seized", crew.first().copied()),
        ];
        self.story = lines.iter().map(|(at, key, seat)| StoryLine { at: *at, key, seat: *seat }).collect();
        self.night_score = [2, 1];
        self.resolve(Side::Police, "Six-minute night complete · minigame next");
    }
    /// District currently suffering a localized power brownout on procedural maps.
    pub fn brownout_district(&self) -> Option<District> {
        (self.map.size != MapSize::Classic && self.power > 0. && self.resolved.is_none())
            .then(|| self.target().district)
    }
    /// Whether the street lights are out for police.
    pub fn dark(&self) -> bool {
        self.config.blackout && self.power > 0. && self.resolved.is_none()
    }
    fn sight_range(&self, viewer: &Actor, eye: (f32, f32), at: (f32, f32)) -> f32 {
        if viewer.side != Side::Police {
            return 25.;
        }
        if viewer.blind > 0. {
            return 2.5;
        }
        let bearing = (at.0 - eye.0).atan2(at.1 - eye.1);
        let in_headlights = viewer.in_car
            && distance(eye, at) <= HEADLIGHT_RANGE
            && wrap(bearing - viewer.car_yaw).abs() < HEADLIGHT_HALF_ANGLE;
        if self.dark() {
            if in_headlights { HEADLIGHT_RANGE } else { BLACKOUT_SIGHT }
        } else if self.brownout_district() == Some(self.map.district_at(at)) && !in_headlights {
            16.
        } else {
            25.
        }
    }
    /// What `viewer` can see from `eye`: in a blackout an officer sees ten
    /// metres, or the usual range inside their own headlights; on procedural
    /// maps a district brownout narrows unlit officer sight to sixteen metres.
    pub(super) fn sees_from(&self, viewer: &Actor, eye: (f32, f32), at: (f32, f32)) -> bool {
        self.visible(eye, at, self.sight_range(viewer, eye, at))
    }
    pub(super) fn sees_actor_from(&self, viewer: &Actor, eye: (f32, f32), target: &Actor) -> bool {
        let mut range = self.sight_range(viewer, eye, target.at);
        if viewer.side == Side::Police && target.side == Side::Crew {
            let speed = target.velocity.0.hypot(target.velocity.1);
            let carrying = self.carrying(target.seat) || target.fake_bag > 0.;
            if target.sneaking && !carrying {
                range = range.min(if self.dark() { 8. } else { 14.5 });
            }
            if self
                .life
                .as_ref()
                .is_some_and(|l| l.crowd_blended(target.at, speed, carrying))
            {
                range = range.min(13.);
            }
        }
        self.visible(eye, target.at, range)
    }
    pub(super) fn sees(&self, viewer: &Actor, at: (f32, f32)) -> bool {
        self.sees_from(viewer, viewer.at, at)
    }
    pub(super) fn sees_actor(&self, viewer: &Actor, target: &Actor) -> bool {
        self.sees_actor_from(viewer, viewer.at, target)
    }
    pub(super) fn views_actor(&self, me: &Actor, target: &Actor) -> bool {
        self.sees_actor_from(me, self.eye_of(me), target)
    }
    /// A prisoner looks through the eyes of the free teammate they follow.
    pub(super) fn eye_of(&self, me: &Actor) -> (f32, f32) {
        self.watched_by(me).map_or(me.at, |mate| mate.at)
    }
    fn watched_by(&self, me: &Actor) -> Option<&Actor> {
        if !me.jailed {
            return None;
        }
        let free = |a: &&Actor| a.side == me.side && !a.jailed && a.seat != me.seat;
        me.watch
            .and_then(|seat| self.actors.iter().filter(free).find(|a| a.seat == seat))
            .or_else(|| {
                self.actors
                    .iter()
                    .filter(free)
                    .min_by_key(|a| (!self.carrying(a.seat), a.seat))
            })
    }
    pub(super) fn watching(&self, me: &Actor) -> Option<u8> {
        self.watched_by(me).map(|a| a.seat)
    }
    /// A prisoner chooses which free teammate to follow.
    pub fn watch(&mut self, seat: u8, target: u8) -> bool {
        let Some(index) = self.index_of(seat) else {
            return false;
        };
        let side = self.actors[index].side;
        let ok = target != seat
            && self
                .actors
                .iter()
                .any(|a| a.seat == target && a.side == side && !a.jailed);
        if ok {
            self.actors[index].watch = Some(target);
        }
        ok
    }
    pub(super) fn views(&self, me: &Actor, at: (f32, f32)) -> bool {
        self.sees_from(me, self.eye_of(me), at)
    }

    /// Whether this seat may take the deal right now.
    pub(super) fn deal_open(&self, me: &Actor) -> bool {
        me.side == Side::Crew
            && me.jailed
            && !me.deal_used
            && self.resolved.is_none()
            && self.job_wait <= 0.
    }
    /// A jailed robber walks free at once; in exchange police get a live
    /// fix on the carrier, or on every free robber when no bag is out.
    /// Once a night for each robber.
    pub fn deal(&mut self, seat: u8) -> bool {
        let Some(index) = self.index_of(seat) else {
            return false;
        };
        if !self.deal_open(&self.actors[index]) {
            return false;
        }
        let jail_exit = self.jail_exit();
        let a = &mut self.actors[index];
        a.deal_used = true;
        a.jailed = false;
        a.locked = false;
        a.jail_left = 0.;
        a.cuff = 0.;
        a.at = jail_exit;
        a.immune = FRESH_OUT_SECONDS;
        a.ram_guard = FRESH_OUT_SECONDS;
        a.path.clear();
        self.tip_until = self.time + TIP_SECONDS;
        self.deeds(seat).deals += 1;
        self.story("talked", Some(seat));
        self.stamp("somebody_talked", Side::Police);
        self.impact("deal", jail_exit);
        true
    }
    /// Where the tip-off points, live, while it lasts.
    pub(super) fn tip_spots(&self) -> Vec<(f32, f32)> {
        if self.time >= self.tip_until {
            return Vec::new();
        }
        let free = || {
            self.actors
                .iter()
                .filter(|a| a.side == Side::Crew && !a.jailed)
        };
        if self.any_carrier() {
            free()
                .filter(|a| self.carrying(a.seat))
                .map(|a| a.at)
                .collect()
        } else {
            free().map(|a| a.at).collect()
        }
    }
    fn lookout_earshot(&self) -> f32 {
        match self.map.size {
            crate::city_map::MapSize::Classic => LOOKOUT_EARSHOT,
            crate::city_map::MapSize::Standard | crate::city_map::MapSize::Large => 80.,
        }
    }
    /// Patrol cars the lookout can hear, while somebody stands on the post.
    pub(super) fn lookout_cars(&self) -> Option<Vec<[f32; 2]>> {
        let lookout = self.lookout_spot();
        let earshot = self.lookout_earshot();
        let manned = self.actors.iter().any(|a| {
            a.side == Side::Crew
                && !a.jailed
                && a.stun <= 0.
                && distance(a.at, lookout) < LOOKOUT_RANGE
        });
        manned.then(|| {
            self.actors
                .iter()
                .filter(|a| a.side == Side::Police && a.in_car)
                .filter(|a| distance(a.car_at, lookout) < earshot)
                .map(|a| [a.car_at.0, a.car_at.1])
                .collect()
        })
    }

    /// Hot loot: the tag on a held bag counts up and flashes, a thrown bag
    /// is caught by the next teammate to reach it.
    pub(super) fn tick_hot_loot(&mut self, dt: f32) {
        self.flashes.retain(|f| f.until > self.time);
        for seat in self.carrier_seats() {
            self.deeds(seat).carried += dt;
        }
        if !self.config.hot_loot {
            return;
        }
        let now = self.time;
        let carriers = self.carrier_seats();
        self.hot_held.retain(|(seat, _)| carriers.contains(seat));
        let mut flashed = Vec::new();
        for seat in carriers {
            match self.hot_held.iter_mut().find(|h| h.0 == seat) {
                Some(held) => {
                    held.1 += dt;
                    if held.1 >= HOT_SECONDS {
                        held.1 = 0.;
                        flashed.push(seat);
                    }
                }
                None => self.hot_held.push((seat, 0.)),
            }
        }
        if self.thrown.is_some_and(|(_, until)| until <= now) {
            self.thrown = None;
        }
        for seat in flashed {
            if let Some(at) = self.actors.iter().find(|a| a.seat == seat).map(|a| a.at) {
                self.flashes.push(Flash {
                    at,
                    until: now + HOT_FLASH_SECONDS,
                });
                self.impact("hot", at);
            }
        }
        // A loose bag is caught by a free robber who walks over it, though
        // not at once by the one who threw it.
        let catchers: Vec<(u8, (f32, f32))> = self
            .actors
            .iter()
            .filter(|a| {
                a.side == Side::Crew
                    && !a.jailed
                    && a.stun <= 0.
                    && a.height <= 0.
                    && self.role(a.seat).is_none()
                    && !self.carrying(a.seat)
            })
            .map(|a| (a.seat, a.at))
            .collect();
        for (seat, at) in catchers {
            if self.thrown.is_some_and(|(thrower, _)| thrower == seat) {
                continue;
            }
            if self.take_bag(seat, at, HOT_CATCH_RANGE) {
                self.impact("pickup", at);
            }
        }
        let tosses: Vec<(u8, f32)> = self
            .actors
            .iter()
            .filter(|a| a.automated && a.side == Side::Crew && !a.jailed && a.stun <= 0.)
            .filter(|a| {
                self.hot_held
                    .iter()
                    .any(|h| h.0 == a.seat && h.1 > HOT_SECONDS - 1.5)
            })
            .filter_map(|a| {
                self.actors
                    .iter()
                    .filter(|m| {
                        m.side == Side::Crew
                            && m.seat != a.seat
                            && !m.jailed
                            && !self.carrying(m.seat)
                            && distance(m.at, a.at) < 5.5
                            && !self.map.sight_blocked(a.at, m.at)
                    })
                    .min_by(|x, y| distance(x.at, a.at).total_cmp(&distance(y.at, a.at)))
                    .map(|m| (a.seat, (m.at.0 - a.at.0).atan2(m.at.1 - a.at.1)))
            })
            .collect();
        for (seat, yaw) in tosses {
            self.toss_bag(seat, yaw);
        }
    }
    /// Throws the carried bag along `yaw`; only with hot loot on.
    pub(super) fn toss_bag(&mut self, seat: u8, yaw: f32) -> bool {
        if !self.config.hot_loot || !self.carrying(seat) {
            return false;
        }
        let Some(a) = self.actors.iter().find(|a| a.seat == seat) else {
            return false;
        };
        if a.jailed || a.stun > 0. || self.role(seat).is_some() {
            return false;
        }
        let yaw = if yaw.is_finite() { yaw } else { a.yaw };
        let from = a.at;
        let mut spot = from;
        for step in 1..=12 {
            let d = HOT_THROW * step as f32 / 12.;
            let p = (from.0 + yaw.sin() * d, from.1 + yaw.cos() * d);
            if !self.map.walkable(p) || self.map.sight_blocked(from, p) {
                break;
            }
            spot = p;
        }
        let until = self.time + 1.;
        self.drop_bag(seat, spot);
        self.thrown = Some((seat, until));
        self.impact("toss", spot);
        true
    }
    /// How close my held bag is to flashing, from 0 to 1.
    pub(super) fn hot_for(&self, me: &Actor) -> Option<f32> {
        if !self.config.hot_loot {
            return None;
        }
        self.carrying(me.seat).then(|| {
            let held = self
                .hot_held
                .iter()
                .find(|h| h.0 == me.seat)
                .map_or(0., |h| h.1);
            (held / HOT_SECONDS).min(1.)
        })
    }
}
const HOT_THROW: f32 = 6.;

#[cfg(test)]
#[path = "city_night_rules_tests.rs"]
mod tests;
