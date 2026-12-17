//! One lobby's run of Port Run, refereed on the server: who plays which
//! side, where every car and person is, the take, heat, the police and how
//! it ends. Clients drive their own cars and feet and report where they are;
//! this checks those reports and decides everything that matters.

use std::collections::BTreeMap;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};

use super::ai::{self, Cop, Mode, Target};
use super::arrest::{self, Hold};
use super::damage::{self, Damage, Handling};
use super::geo::{Frame, LatLon};
use super::heat::{self, Heat};
use super::loader::Loader;
use super::map::{Map, P, RoadClass, dist};
use super::pursuit::{Phase as Chase, Pursuit};
use super::rules::{self, Class, Colour, Contract, GATE, GATE_RADIUS, PORT, PRECINCTS, Settings, TOWNS, Tier};
use super::take::{self, Entry, Odds, Outcome, Take};
use super::tuning;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Thief,
    Cop,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    #[default]
    Walk,
    Run,
    Crouch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Foot {
    pub x: f64,
    pub z: f64,
    pub h: f64,
    pub s: f64,
    #[serde(default)]
    pub stance: Stance,
    #[serde(default)]
    pub flash: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum Place {
    Foot,
    Seat { vehicle: usize, driver: bool },
}

#[derive(Clone, Debug, Serialize)]
pub struct Player {
    pub name: String,
    pub role: Option<Role>,
    pub place: Place,
    pub arrested: bool,
    #[serde(skip)]
    pub foot: Foot,
    #[serde(skip)]
    caught: Hold,
    #[serde(skip)]
    foot_at: f64,
    #[serde(skip)]
    pub online: bool,
    #[serde(skip)]
    spikes_left: u8,
    #[serde(skip)]
    respawn_at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Crew,
    Parked,
    Stolen,
    Cruiser,
}

#[derive(Clone, Debug, Serialize)]
pub struct Vehicle {
    pub id: usize,
    pub kind: Kind,
    pub class: Class,
    pub colour: Colour,
    pub tier: Tier,
    #[serde(skip)]
    pub town: Option<usize>,
    pub x: f64,
    pub z: f64,
    pub h: f64,
    #[serde(skip)]
    pub s: f64,
    pub lights: bool,
    pub siren: bool,
    pub spotlight: bool,
    pub damage: Damage,
    pub driver: Option<String>,
    pub riders: Vec<String>,
    pub owner: Option<String>,
    #[serde(skip)]
    heat: Heat,
    #[serde(skip)]
    pose_at: f64,
    #[serde(skip)]
    prev: P,
    #[serde(skip)]
    junction: Option<usize>,
    #[serde(skip)]
    stopped_for: f64,
    #[serde(skip)]
    flagged: bool,
    #[serde(skip)]
    horn: bool,
    #[serde(skip)]
    taken_at: f64,
    /// The limit of the road it is on, and what last built its heat and until when that is worth saying.
    #[serde(skip)]
    limit: f64,
    #[serde(skip)]
    heat_why: Option<(&'static str, f64)>,
    #[serde(skip)]
    told_finished: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PingKind {
    Mark,
    Pickup,
    Danger,
    Radio,
    Witness,
    Reader,
    Report,
    Flagged,
    Seen,
    Alarm,
}

impl PingKind {
    pub fn for_cops(self) -> bool {
        !matches!(self, PingKind::Mark | PingKind::Pickup | PingKind::Danger)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Ping {
    pub id: u32,
    pub kind: PingKind,
    pub x: f64,
    pub z: f64,
    pub text: String,
    pub at: f64,
    pub by: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Spike {
    pub id: u32,
    pub a: P,
    pub b: P,
    pub until: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome2 {
    Delivered,
    Arrested,
    Timeout,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub driven: f64,
    pub pursuits: u32,
    pub spikes_hit: u32,
    pub spin_outs: u32,
    pub witnesses: u32,
    pub plate_hits: u32,
    pub foot_arrests: u32,
    pub peak_heat: f64,
}

/// What ended the run, for telling both sides how it went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    Delivered,
    BoxedIn,
    Disabled,
    CaughtOnFoot,
    Timeout,
}

#[derive(Clone, Debug, Serialize)]
pub struct Results {
    pub outcome: Outcome2,
    pub ending: Ending,
    pub payout: i64,
    pub condition: f64,
    pub seconds: f64,
    pub stats: Stats,
    pub thieves: Vec<String>,
    pub cops: Vec<String>,
    pub car: Option<String>,
}

impl Results {
    pub fn winners(&self) -> &[String] {
        if self.outcome == Outcome2::Delivered {
            &self.thieves
        } else {
            &self.cops
        }
    }

    pub fn losers(&self) -> &[String] {
        if self.outcome == Outcome2::Delivered {
            &self.cops
        } else {
            &self.thieves
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum Phase {
    Setup,
    Loading { since: f64 },
    Running { started: f64, ends: f64 },
    Ended { results: Results },
}

/// Something that just happened, for one side or everyone.
#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub to: Audience,
    #[serde(flatten)]
    pub what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    All,
    Thieves,
    Cops,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum What {
    Notice {
        text: String,
    },
    Alarm {
        vehicle: usize,
        until: f64,
    },
    PorchLight {
        x: f64,
        z: f64,
    },
    Bark {
        x: f64,
        z: f64,
    },
    Take {
        result: String,
    },
    Pursuit {
        started: bool,
    },
    Spin {
        vehicle: usize,
        side: f64,
    },
    Spiked {
        vehicle: usize,
    },
    Arrested {
        user_id: String,
    },
    Correction {
        vehicle: Option<usize>,
        /// Whose person a correction on foot is for; everyone else ignores it.
        #[serde(skip_serializing_if = "Option::is_none")]
        user: Option<String>,
        x: f64,
        z: f64,
        h: f64,
    },
    Ended {
        outcome: Outcome2,
    },
    Started,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct VehiclePose {
    pub x: f64,
    pub z: f64,
    pub h: f64,
    pub s: f64,
    #[serde(default)]
    pub lights: bool,
    #[serde(default)]
    pub horn: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Msg {
    Role {
        role: Option<Role>,
    },
    Settings {
        settings: Settings,
    },
    Start,
    Rematch,
    Vehicle {
        id: usize,
        pose: VehiclePose,
    },
    Foot {
        foot: Foot,
    },
    Enter {
        vehicle: usize,
        #[serde(default)]
        driver: bool,
    },
    Exit,
    TakeStart {
        vehicle: usize,
    },
    TakeChoose {
        entry: Entry,
    },
    TakePress {
        t: f64,
    },
    TakeHold {
        t: f64,
        hold: bool,
    },
    TakeAbandon,
    Impact {
        vehicle: usize,
        x: f64,
        z: f64,
        speed: f64,
    },
    Siren {
        on: bool,
    },
    Spotlight {
        on: bool,
    },
    Spike,
    /// Puts the sender's stopped car back on the nearest road.
    Respawn,
    Ping {
        kind: PingKind,
        x: f64,
        z: f64,
        #[serde(default)]
        text: String,
    },
    Dev {
        cmd: Dev,
    },
}

/// A player asking for the way from where they are to their target. Answered
/// to that player alone, outside the refereed messages.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct RouteAsk {
    pub from: P,
    pub to: P,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Dev {
    Vehicle { id: usize, x: f64, z: f64, h: f64 },
    Me { x: f64, z: f64 },
    ReportNow,
    EndIn { seconds: f64 },
}

const MAX_JUMP: f64 = 20.0;
const PING_FOR: f64 = 75.0;
const SPIKES_PER_COP: u8 = 2;
/// Meters between cruisers lined up at a precinct.
const CRUISER_GAP: f64 = 12.0;
const COP_SIGHT: f64 = 90.0;
const SPOTLIGHT_SIGHT: f64 = 160.0;
const SPOTLIGHT_CONE: f64 = 0.28;
const REPORT_AFTER: f64 = 120.0;
const LOOKOUT_WARN: f64 = 160.0;
const READER_RANGE: f64 = 30.0;
/// Seconds the crew is told what last built their heat.
const HEAT_WHY_FOR: f64 = 2.5;
/// Routes plate readers watch, as the tiles name them by network and number: Routes 1, 9 and 22, the Turnpike,
/// Interstates 78 and 280, the Parkway and McCarter Highway.
const WATCHED: &[&str] = &[
    "us-highway 1",
    "us-highway 9",
    "us-highway 22",
    "us-interstate 95",
    "us-interstate 78",
    "us-interstate 280",
    "us-state 21",
    "road GSP",
];

pub struct Heist {
    pub settings: Settings,
    pub phase: Phase,
    pub contract: Option<Contract>,
    pub players: BTreeMap<String, Player>,
    pub vehicles: Vec<Vehicle>,
    pub cops: Vec<Cop>,
    pub take: Option<Take>,
    pub spikes: Vec<Spike>,
    pub readers: Vec<P>,
    pub pings: Vec<Ping>,
    pub pursuit: Pursuit,
    pub report_at: Option<f64>,
    pub reported: bool,
    pub stats: Stats,
    pub frame: Frame,
    pub dev: bool,
    pub events: Vec<Event>,
    /// Goes up when the parked car list changes, so clients refetch it.
    pub world_version: u32,
    loader: Option<Loader>,
    rng: StdRng,
    next_id: u32,
    box_hold: Hold,
    disabled_hold: Hold,
    warn_at: f64,
    want_at: f64,
    readers_from: usize,
    spike_at: f64,
    block_at: f64,
    stolen_from: Option<P>,
    witness_seen: bool,
    delivered: Option<usize>,
    /// The towns dispatch tells police to expect a crew in, once it has said so.
    tip: Vec<usize>,
    tip_told: bool,
    reckless_for: f64,
    reckless_at: f64,
    reckless_live: bool,
    spin_at: f64,
}

fn heading(dx: f64, dz: f64) -> f64 {
    dx.atan2(-dz)
}

fn compass(h: f64) -> &'static str {
    const POINTS: [&str; 8] = [
        "north",
        "northeast",
        "east",
        "southeast",
        "south",
        "southwest",
        "west",
        "northwest",
    ];
    POINTS[((h.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * 8.0).round() as usize) % 8]
}

/// The point a distance back from the end of a line, along it.
fn back_along(line: &[P], back: f64) -> P {
    let mut left = back;
    for pair in line.windows(2).rev() {
        let (a, b) = (pair[0], pair[1]);
        let len = dist(a, b);
        if left <= len && len > 0.0 {
            let t = left / len;
            return (b.0 + (a.0 - b.0) * t, b.1 + (a.1 - b.1) * t);
        }
        left -= len;
    }
    line.first().copied().unwrap_or((0.0, 0.0))
}

impl Heist {
    pub fn new(dev: bool, seed: u64) -> Heist {
        Heist {
            settings: Settings::default(),
            phase: Phase::Setup,
            contract: None,
            players: BTreeMap::new(),
            vehicles: Vec::new(),
            cops: Vec::new(),
            take: None,
            spikes: Vec::new(),
            readers: Vec::new(),
            pings: Vec::new(),
            pursuit: Pursuit::default(),
            report_at: None,
            reported: false,
            stats: Stats::default(),
            frame: Frame::new(PORT.into()),
            dev,
            events: Vec::new(),
            world_version: 0,
            loader: None,
            rng: StdRng::seed_from_u64(seed),
            next_id: 1,
            box_hold: Hold::default(),
            disabled_hold: Hold::default(),
            warn_at: 0.0,
            want_at: 0.0,
            readers_from: 0,
            spike_at: -100.0,
            block_at: -100.0,
            stolen_from: None,
            witness_seen: false,
            delivered: None,
            tip: Vec::new(),
            tip_told: false,
            reckless_for: 0.0,
            reckless_at: -tuning::RECKLESS_EVERY,
            reckless_live: false,
            spin_at: -tuning::SPIN_EVERY,
        }
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    fn say(&mut self, to: Audience, what: What) {
        self.events.push(Event { to, what });
    }

    fn notice(&mut self, to: Audience, text: impl Into<String>) {
        self.say(to, What::Notice { text: text.into() });
    }

    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Running { .. })
    }

    pub fn join(&mut self, user_id: &str, name: &str) {
        let p = self.players.entry(user_id.to_string()).or_insert_with(|| Player {
            name: name.to_string(),
            role: None,
            place: Place::Foot,
            arrested: false,
            foot: Foot::default(),
            caught: Hold::default(),
            foot_at: 0.0,
            online: true,
            spikes_left: SPIKES_PER_COP,
            respawn_at: 0.0,
        });
        p.online = true;
        p.name = name.to_string();
    }

    pub fn leave(&mut self, user_id: &str) {
        if let Some(p) = self.players.get_mut(user_id) {
            p.online = false;
            if matches!(self.phase, Phase::Setup) {
                self.players.remove(user_id);
            }
        }
        for v in &mut self.vehicles {
            if v.driver.as_deref() == Some(user_id) {
                v.driver = None;
            }
        }
    }

    pub fn count(&self, role: Role) -> usize {
        self.players
            .values()
            .filter(|p| p.role == Some(role) && p.online)
            .count()
    }

    fn thieves(&self) -> Vec<String> {
        self.players
            .iter()
            .filter(|(_, p)| p.role == Some(Role::Thief))
            .map(|(k, _)| k.clone())
            .collect()
    }

    fn cop_players(&self) -> Vec<String> {
        self.players
            .iter()
            .filter(|(_, p)| p.role == Some(Role::Cop))
            .map(|(k, _)| k.clone())
            .collect()
    }

    fn map(&self) -> Option<std::sync::MutexGuard<'_, Map>> {
        self.loader.as_ref().map(|l| l.map.lock().unwrap())
    }

    pub fn handle(&mut self, user: &str, host: bool, msg: Msg, now: f64) -> Result<(), &'static str> {
        match msg {
            Msg::Role { role } => {
                if !matches!(self.phase, Phase::Setup) {
                    return Err("Sides are picked before the run starts");
                }
                let room = match role {
                    Some(Role::Thief) => self.count(Role::Thief) < self.settings.max_thieves as usize,
                    Some(Role::Cop) => self.count(Role::Cop) < self.settings.max_cops as usize,
                    None => true,
                };
                let p = self.players.get_mut(user).ok_or("Join first")?;
                if p.role == role {
                    return Ok(());
                }
                if !room {
                    return Err("That side is full");
                }
                p.role = role;
                Ok(())
            }
            Msg::Settings { settings } => {
                if !host || !matches!(self.phase, Phase::Setup) {
                    return Err("Only the host sets up the run");
                }
                self.settings = settings.checked();
                Ok(())
            }
            Msg::Start => {
                if !host || !matches!(self.phase, Phase::Setup) {
                    return Err("Only the host starts the run");
                }
                if self.count(Role::Thief) == 0 {
                    return Err("Someone has to be a thief");
                }
                self.begin(now);
                Ok(())
            }
            Msg::Rematch => {
                if !host || !matches!(self.phase, Phase::Ended { .. }) {
                    return Err("Only the host starts another run");
                }
                let keep: Vec<(String, String, Option<Role>)> = self
                    .players
                    .iter()
                    .filter(|(_, p)| p.online)
                    .map(|(k, p)| (k.clone(), p.name.clone(), p.role))
                    .collect();
                let settings = self.settings;
                *self = Heist::new(self.dev, self.rng.random());
                self.settings = settings;
                for (id, name, role) in keep {
                    self.join(&id, &name);
                    self.players.get_mut(&id).unwrap().role = role;
                }
                Ok(())
            }
            // Cars and feet still reporting after the whistle are not an error.
            Msg::Vehicle { .. } | Msg::Foot { .. } | Msg::Impact { .. } if !self.running() => Ok(()),
            _ if !self.running() => Err("The run is not on"),
            Msg::Vehicle { id, pose } => self.vehicle_pose(user, id, pose, now),
            Msg::Foot { foot } => self.foot_pose(user, foot, now),
            Msg::Enter { vehicle, driver } => self.enter(user, vehicle, driver),
            Msg::Exit => self.exit(user),
            Msg::TakeStart { vehicle } => self.take_start(user, vehicle),
            Msg::TakeChoose { entry } => self.take_choose(user, entry, now),
            // A press or a release that lands just after the car started, or the take ended, is not an error.
            Msg::TakePress { t } => {
                if let Some(take) = self.take.as_mut().filter(|t| t.thief == user) {
                    let out = take.press(t, now, &mut self.rng);
                    self.after_take(out, now);
                }
                Ok(())
            }
            Msg::TakeHold { t, hold } => {
                let assist = self.assist();
                if let Some(take) = self.take.as_mut().filter(|t| t.thief == user) {
                    let out = take.hold(t, hold, now, assist);
                    self.after_take(out, now);
                }
                Ok(())
            }
            Msg::TakeAbandon => {
                if self.take.as_ref().is_some_and(|t| t.thief == user) {
                    self.take = None;
                }
                Ok(())
            }
            Msg::Impact { vehicle, x, z, speed } => {
                let v = self.vehicles.get_mut(vehicle).ok_or("No such car")?;
                if v.driver.as_deref() != Some(user) || !speed.is_finite() {
                    return Ok(());
                }
                v.damage.hit(x, z, speed.clamp(0.0, 60.0));
                if speed > 4.0 {
                    v.heat.add(speed * 1.2);
                    v.heat_why = Some(("crash", now + HEAT_WHY_FOR));
                }
                Ok(())
            }
            Msg::Siren { on } | Msg::Spotlight { on } if self.role(user) != Some(Role::Cop) => {
                let _ = on;
                Err("Only cops have those")
            }
            Msg::Siren { on } => {
                if let Some(v) = self.cruiser_of(user) {
                    self.vehicles[v].siren = on;
                }
                Ok(())
            }
            Msg::Spotlight { on } => {
                if let Some(v) = self.cruiser_of(user) {
                    self.vehicles[v].spotlight = on;
                }
                Ok(())
            }
            Msg::Spike => self.deploy_spike(user, now),
            Msg::Respawn => self.respawn(user, now),
            Msg::Ping { kind, x, z, text } => self.ping_from(user, kind, x, z, text, now),
            Msg::Dev { cmd } => {
                if !self.dev {
                    return Err("Not here");
                }
                match cmd {
                    Dev::Vehicle { id, x, z, h } => {
                        if let Some(v) = self.vehicles.get_mut(id) {
                            v.x = x;
                            v.z = z;
                            v.h = h;
                            v.prev = (x, z);
                            self.say(
                                Audience::All,
                                What::Correction {
                                    vehicle: Some(id),
                                    user: None,
                                    x,
                                    z,
                                    h,
                                },
                            );
                        }
                    }
                    Dev::Me { x, z } => {
                        if let Some(p) = self.players.get_mut(user) {
                            p.foot.x = x;
                            p.foot.z = z;
                        }
                        self.say(
                            Audience::All,
                            What::Correction {
                                vehicle: None,
                                user: Some(user.to_string()),
                                x,
                                z,
                                h: 0.0,
                            },
                        );
                    }
                    Dev::ReportNow => self.report_at = Some(now),
                    Dev::EndIn { seconds } => {
                        if let Phase::Running { ends, .. } = &mut self.phase {
                            *ends = now + seconds;
                        }
                    }
                }
                Ok(())
            }
        }
    }

    fn role(&self, user: &str) -> Option<Role> {
        self.players.get(user).and_then(|p| p.role)
    }

    fn cruiser_of(&self, user: &str) -> Option<usize> {
        self.vehicles
            .iter()
            .position(|v| v.kind == Kind::Cruiser && v.owner.as_deref() == Some(user))
    }

    fn begin(&mut self, now: f64) {
        self.contract = Some(Contract::pick(&mut self.rng, self.settings.length()));
        let loader = Loader::new(self.frame);
        let c = self.contract.clone().unwrap();
        for &t in &c.towns {
            let (x, z) = self.frame.to_world(TOWNS[t].centre.into());
            loader.want_circle(x, z, TOWNS[t].radius + 200.0);
        }
        loader.want_around(GATE.0, GATE.1, 1);
        // Every town's roads, not only this order's: police patrol and are tipped off to others.
        let mut places = vec![GATE];
        places.extend(TOWNS.iter().map(|t| self.frame.to_world(t.centre.into())));
        loader.want_roads_between(&places, tuning::ROADS_PAD);
        for p in PRECINCTS {
            let (x, z) = self.frame.to_world((*p).into());
            loader.want_around(x, z, 0);
        }
        self.loader = Some(loader);
        self.phase = Phase::Loading { since: now };
        self.notice(Audience::All, "Loading the map for the run");
    }

    fn vehicle(&mut self, kind: Kind, class: Class, colour: Colour, tier: Tier, at: P, h: f64) -> usize {
        let id = self.vehicles.len();
        self.vehicles.push(Vehicle {
            id,
            kind,
            class,
            colour,
            tier,
            town: None,
            x: at.0,
            z: at.1,
            h,
            s: 0.0,
            lights: kind != Kind::Parked,
            siren: false,
            spotlight: false,
            damage: Damage::default(),
            driver: None,
            riders: Vec::new(),
            owner: None,
            heat: Heat::default(),
            pose_at: 0.0,
            prev: at,
            junction: None,
            stopped_for: 0.0,
            flagged: false,
            horn: false,
            taken_at: 0.0,
            limit: RoadClass::Minor.limit(),
            heat_why: None,
            told_finished: false,
        });
        id
    }

    /// A spot on the road near a point, facing along it.
    fn road_spot(map: &Map, p: P, r: f64) -> Option<(P, f64)> {
        let (seg, q, _) = map.nearest_road(p, r)?;
        let s = &map.segs[seg];
        let (dx, dz) = (s.b.0 - s.a.0, s.b.1 - s.a.1);
        let len = dx.hypot(dz).max(0.01);
        let lane = s.half * 0.45;
        Some(((q.0 - dz / len * lane, q.1 + dx / len * lane), heading(dx, dz)))
    }

    fn spawn(&mut self, now: f64) {
        let loader = self.loader.clone().unwrap();
        let map = loader.map.lock().unwrap();
        let contract = self.contract.clone().unwrap();
        let mut spots: Vec<(usize, P, f64, bool)> = Vec::new();
        for &t in &contract.towns {
            let town = TOWNS[t];
            let centre = self.frame.to_world(town.centre.into());
            spots.extend(
                parking_spots(&map, centre, town.radius, &mut self.rng)
                    .into_iter()
                    .map(|(p, h, drive)| (t, p, h, drive)),
            );
        }
        let gate = Self::road_spot(&map, GATE, 300.0).unwrap_or((GATE, 0.0));
        let precincts: Vec<(P, f64)> = PRECINCTS
            .iter()
            .map(|p| {
                let w = self.frame.to_world((*p).into());
                Self::road_spot(&map, w, 400.0).unwrap_or((w, 0.0))
            })
            .collect();
        let towns: Vec<P> = contract
            .towns
            .iter()
            .map(|&t| self.frame.to_world(TOWNS[t].centre.into()))
            .collect();
        drop(map);

        // The parked cars: a mix, with a handful that fit the contract in each town.
        let mut per_town: BTreeMap<usize, usize> = BTreeMap::new();
        for (town, at, h, _) in &spots {
            let fits = *per_town.get(town).unwrap_or(&0) < 6 && self.rng.random_bool(0.18);
            let class = if fits {
                contract.class
            } else {
                Class::PARKED[self.rng.random_range(0..4)]
            };
            let colour = if fits {
                *Colour::ALL
                    .iter()
                    .filter(|c| c.group() == contract.shade)
                    .nth(self.rng.random_range(0..2))
                    .unwrap_or(&Colour::Black)
            } else {
                Colour::ALL[self.rng.random_range(0..Colour::ALL.len())]
            };
            if contract.matches(class, colour) {
                *per_town.entry(*town).or_default() += 1;
            }
            let tier = Tier([1, 1, 2, 2, 3][self.rng.random_range(0..5)]);
            let id = self.vehicle(Kind::Parked, class, colour, tier, *at, *h);
            self.vehicles[id].town = Some(*town);
        }

        let van = self.vehicle(Kind::Crew, Class::Van, Colour::Grey, Tier(1), gate.0, gate.1);
        for (i, t) in self.thieves().iter().enumerate() {
            let p = self.players.get_mut(t).unwrap();
            p.place = Place::Seat {
                vehicle: van,
                driver: i == 0,
            };
            p.foot = Foot {
                x: gate.0.0,
                z: gate.0.1,
                ..Foot::default()
            };
            if i == 0 {
                self.vehicles[van].driver = Some(t.clone());
            } else {
                self.vehicles[van].riders.push(t.clone());
            }
        }
        for (i, c) in self.cop_players().iter().enumerate() {
            let (at, h) = precincts[i % precincts.len()];
            // Back along the street from the precinct's spot, where an AI cruiser pulls out.
            let back = CRUISER_GAP * (1 + i / precincts.len()) as f64;
            let at = (at.0 - h.sin() * back, at.1 + h.cos() * back);
            let id = self.vehicle(Kind::Cruiser, Class::Cruiser, Colour::White, Tier(1), at, h);
            self.vehicles[id].owner = Some(c.clone());
            self.vehicles[id].driver = Some(c.clone());
            let p = self.players.get_mut(c).unwrap();
            p.place = Place::Seat {
                vehicle: id,
                driver: true,
            };
            p.foot = Foot {
                x: at.0,
                z: at.1,
                ..Foot::default()
            };
        }
        let map = loader.map.lock().unwrap();
        for i in 0..self.settings.difficulty.ai_cops() {
            let at = if i % 2 == 0 {
                precincts[i % precincts.len()].0
            } else {
                towns[i % towns.len()]
            };
            self.cops.push(Cop::new(format!("ai-{}", i + 1), &map, at));
        }
        drop(map);
        let mut decoys: Vec<usize> = (0..TOWNS.len()).filter(|t| !contract.towns.contains(t)).collect();
        decoys.sort_by(|a, b| {
            let off = |t: usize| (TOWNS[t].road_km - TOWNS[contract.towns[0]].road_km).abs();
            off(*a).total_cmp(&off(*b))
        });
        decoys.truncate(3);
        self.tip = contract.towns.clone();
        for _ in 0..tuning::TIP_DECOYS.min(decoys.len()) {
            self.tip
                .push(decoys.swap_remove(self.rng.random_range(0..decoys.len())));
        }
        self.tip.sort_unstable();
        let minutes = contract.minutes() as f64;
        self.phase = Phase::Running {
            started: now,
            ends: now + minutes * 60.0,
        };
        self.world_version += 1;
        self.say(Audience::All, What::Started);
        self.notice(Audience::Thieves, format!("The buyer wants a {}", contract.describe()));
        self.notice(Audience::Cops, "Night shift. Patrol and wait for reports");
    }

    fn vehicle_pose(&mut self, user: &str, id: usize, pose: VehiclePose, now: f64) -> Result<(), &'static str> {
        let v = self.vehicles.get_mut(id).ok_or("No such car")?;
        if v.driver.as_deref() != Some(user) {
            // A pose sent just before getting out lands after it.
            return Ok(());
        }
        let finite = [pose.x, pose.z, pose.h, pose.s].iter().all(|n| n.is_finite());
        let dt = (now - v.pose_at).clamp(0.05, 2.0);
        let cap = v.damage.handling().top_speed.max(4.0) * 1.3 + 6.0;
        let moved = dist((v.x, v.z), (pose.x, pose.z));
        if !finite || moved > cap * dt + MAX_JUMP {
            let (x, z, h) = (v.x, v.z, v.h);
            self.say(
                Audience::All,
                What::Correction {
                    vehicle: Some(id),
                    user: None,
                    x,
                    z,
                    h,
                },
            );
            return Ok(());
        }
        v.x = pose.x;
        v.z = pose.z;
        v.h = pose.h;
        v.s = pose.s.clamp(-15.0, cap);
        v.lights = pose.lights;
        v.horn |= pose.horn;
        v.pose_at = now;
        self.stats.driven += moved;
        for p in self.players.values_mut() {
            if p.place
                == (Place::Seat {
                    vehicle: id,
                    driver: true,
                })
                || matches!(p.place, Place::Seat { vehicle, .. } if vehicle == id)
            {
                p.foot.x = pose.x;
                p.foot.z = pose.z;
            }
        }
        Ok(())
    }

    fn foot_pose(&mut self, user: &str, foot: Foot, now: f64) -> Result<(), &'static str> {
        let p = self.players.get_mut(user).ok_or("Join first")?;
        if p.place != Place::Foot || p.arrested {
            return Ok(());
        }
        let dt = (now - p.foot_at).clamp(0.05, 2.0);
        let moved = dist((p.foot.x, p.foot.z), (foot.x, foot.z));
        if ![foot.x, foot.z, foot.h, foot.s].iter().all(|n| n.is_finite()) || moved > 8.0 * dt + 3.0 {
            let (x, z, h) = (p.foot.x, p.foot.z, p.foot.h);
            let user = Some(user.to_string());
            self.say(
                Audience::All,
                What::Correction {
                    vehicle: None,
                    user,
                    x,
                    z,
                    h,
                },
            );
            return Ok(());
        }
        p.foot = Foot {
            s: foot.s.clamp(0.0, 7.0),
            ..foot
        };
        p.foot_at = now;
        Ok(())
    }

    fn enter(&mut self, user: &str, id: usize, want_driver: bool) -> Result<(), &'static str> {
        let p = self.players.get(user).ok_or("Join first")?;
        if p.place != Place::Foot || p.arrested {
            return Err("You are not on foot");
        }
        let role = p.role;
        let at = (p.foot.x, p.foot.z);
        let v = self.vehicles.get(id).ok_or("No such car")?;
        if dist(at, (v.x, v.z)) > 5.0 {
            return Err("Get closer to the car");
        }
        let allowed = match (role, v.kind) {
            (Some(Role::Thief), Kind::Crew | Kind::Stolen) => true,
            (Some(Role::Cop), Kind::Cruiser) => v.owner.as_deref() == Some(user),
            _ => false,
        };
        if !allowed {
            return Err(if v.kind == Kind::Parked {
                "It is locked. Take it first"
            } else {
                "That car is not yours"
            });
        }
        let driver = v.driver.is_none() && (want_driver || v.riders.len() >= 3 || v.riders.is_empty());
        if !driver && v.riders.len() >= 3 {
            return Err("No seats left");
        }
        let v = &mut self.vehicles[id];
        if driver {
            v.driver = Some(user.to_string());
            v.pose_at = 0.0;
        } else {
            v.riders.push(user.to_string());
        }
        self.players.get_mut(user).unwrap().place = Place::Seat { vehicle: id, driver };
        Ok(())
    }

    fn exit(&mut self, user: &str) -> Result<(), &'static str> {
        let p = self.players.get(user).ok_or("Join first")?;
        let Place::Seat { vehicle, driver } = p.place else {
            return Ok(());
        };
        let v = &mut self.vehicles[vehicle];
        if driver {
            v.driver = None;
            v.s = 0.0;
        }
        v.riders.retain(|r| r != user);
        let side = if driver { -2.4 } else { 2.4 };
        let (x, z, h) = (v.x + v.h.cos() * side, v.z + v.h.sin() * side, v.h);
        let p = self.players.get_mut(user).unwrap();
        p.place = Place::Foot;
        p.foot = Foot {
            x,
            z,
            h,
            ..Foot::default()
        };
        p.foot_at = 0.0;
        let user = Some(user.to_string());
        self.say(
            Audience::All,
            What::Correction {
                vehicle: None,
                user,
                x,
                z,
                h,
            },
        );
        Ok(())
    }

    fn take_start(&mut self, user: &str, id: usize) -> Result<(), &'static str> {
        let p = self.players.get(user).ok_or("Join first")?;
        if p.role != Some(Role::Thief) || p.place != Place::Foot || p.arrested {
            return Err("Only a thief on foot can do that");
        }
        let v = self.vehicles.get(id).ok_or("No such car")?;
        if v.kind != Kind::Parked {
            return Err("That car is not parked");
        }
        if dist((p.foot.x, p.foot.z), (v.x, v.z)) > 3.5 {
            return Err("Get to the car door");
        }
        if self.take.as_ref().is_some_and(|t| t.thief != user) {
            return Err("Someone in the crew is already at a car");
        }
        let tier = v.tier;
        self.take = Some(Take::new(id, user, tier));
        Ok(())
    }

    fn take_choose(&mut self, user: &str, entry: Entry, now: f64) -> Result<(), &'static str> {
        let car = self
            .take
            .as_ref()
            .filter(|t| t.thief == user)
            .map(|t| t.car)
            .ok_or("You are not at a car")?;
        let town = self.vehicles[car].town;
        let odds = Odds {
            unlocked_bonus: town.map(|t| TOWNS[t].unlocked_bonus).unwrap_or(0.0) + 0.02,
        };
        let take = self.take.as_mut().unwrap();
        let out = take.choose(entry, now, odds, &mut self.rng);
        self.after_take(out, now);
        Ok(())
    }

    fn after_take(&mut self, out: Outcome, now: f64) {
        let Some(take) = self.take.clone() else { return };
        let car = take.car;
        let label = match out {
            Outcome::Opened => "open",
            Outcome::StillLocked => "locked",
            Outcome::LockStarted => "lock",
            Outcome::Hit => "hit",
            Outcome::Miss => "miss",
            Outcome::Smashed { .. } => "smashed",
            Outcome::SpareKey => "spare_key",
            Outcome::Started => "started",
            Outcome::Ignored => return,
        };
        self.say(Audience::Thieves, What::Take { result: label.into() });
        // A smash can also turn up a spare key, which reports as the key.
        if take.window_broken && !self.vehicles[car].damage.window_broken {
            self.vehicles[car].damage.break_window();
            if let Some(alarm) = take.alarm {
                self.say(
                    Audience::All,
                    What::Alarm {
                        vehicle: car,
                        until: alarm.until,
                    },
                );
            }
        }
        if matches!(out, Outcome::Miss) {
            let (x, z) = (self.vehicles[car].x, self.vehicles[car].z);
            self.noise(x, z);
        }
        if take.started() {
            self.car_taken(&take, now);
        }
    }

    fn car_taken(&mut self, take: &Take, now: f64) {
        let car = take.car;
        // A report names the car it was made about; once that one is a wreck, the next starts unreported.
        if self
            .stolen()
            .is_some_and(|earlier| self.vehicles[earlier].damage.disabled())
        {
            self.reported = false;
            self.report_at = None;
        }
        let v = &mut self.vehicles[car];
        v.kind = Kind::Stolen;
        v.lights = true;
        v.driver = Some(take.thief.clone());
        v.pose_at = 0.0;
        v.taken_at = now;
        let at = (v.x, v.z);
        self.stolen_from = Some(at);
        if let Some(p) = self.players.get_mut(&take.thief) {
            p.place = Place::Seat {
                vehicle: car,
                driver: true,
            };
        }
        let soon = if self.witness_seen {
            20.0
        } else {
            REPORT_AFTER + self.rng.random_range(-30.0..30.0)
        };
        self.report_at = Some(match (self.report_at, take.witness_due()) {
            (Some(r), _) => r.min(now + soon),
            (None, Some(w)) => (w + 10.0).min(now + soon),
            (None, None) => now + soon,
        });
        self.take = None;
        self.world_version += 1;
        self.notice(Audience::Thieves, "It is running. Get it to the port");
    }

    fn assist(&self) -> f64 {
        let Some(take) = &self.take else { return 1.0 };
        let car = &self.vehicles[take.car];
        let lookouts = self
            .players
            .iter()
            .filter(|(id, p)| {
                **id != take.thief
                    && p.role == Some(Role::Thief)
                    && p.place == Place::Foot
                    && !p.arrested
                    && dist((p.foot.x, p.foot.z), (car.x, car.z)) <= take::LOOKOUT_RANGE
            })
            .count();
        take::assist(lookouts)
    }

    /// Dispatch names the towns to expect a crew in, so police have somewhere to be from the start.
    fn tip_off(&mut self, now: f64, started: f64) {
        if self.tip_told || now - started < tuning::TIP_AFTER {
            return;
        }
        self.tip_told = true;
        let names: Vec<&str> = self.tip.iter().map(|&t| TOWNS[t].name).collect();
        let (last, rest) = names.split_last().unwrap_or((&"town", &[]));
        let towns = if rest.is_empty() {
            last.to_string()
        } else {
            format!("{} or {}", rest.join(", "), last)
        };
        self.notice(
            Audience::Cops,
            format!("Dispatch: word is a crew is after a car in {towns} tonight"),
        );
    }

    /// A crew car driven hot for long enough gets called in, with roughly where and which way.
    fn reckless(&mut self, now: f64, dt: f64) {
        let Some(t) = self.target() else { return };
        let v = &self.vehicles[t];
        let hot = v.driver.is_some() && v.heat.value >= tuning::RECKLESS_HEAT && v.s.abs() > 5.0;
        if !hot {
            self.reckless_for = 0.0;
            self.reckless_live = false;
            return;
        }
        self.reckless_for += dt;
        if self.pursuit.active() {
            return;
        }
        let first = !self.reckless_live;
        let wait = if first {
            tuning::RECKLESS_EVERY
        } else {
            tuning::RECKLESS_UPDATE
        };
        if (first && self.reckless_for < tuning::RECKLESS_HOLD) || now - self.reckless_at < wait {
            return;
        }
        self.reckless_live = true;
        self.reckless_at = now;
        let (x, z, h, s) = (v.x, v.z, v.h, v.s.abs());
        let fuzz = tuning::RECKLESS_FUZZ;
        let (x, z) = (
            x + self.rng.random_range(-fuzz..fuzz),
            z + self.rng.random_range(-fuzz..fuzz),
        );
        let text = format!("Reckless driver reported, heading {}", compass(h));
        // While the driving stays hot the calls keep coming, and the one call on the map moves with them.
        self.pings.retain(|p| !p.text.starts_with("Reckless driver"));
        self.ping(PingKind::Witness, x, z, &text, now, None);
        let lead = s * tuning::RECKLESS_LEAD;
        self.dispatch(x + h.sin() * lead, z - h.cos() * lead, tuning::RECKLESS_UNITS);
        if first {
            self.notice(Audience::Cops, text);
            self.notice(
                Audience::Thieves,
                "Someone called in your driving. Ease off or police will keep hearing where you are",
            );
        }
    }

    /// Sends free AI units to sit on the road back to the port, so a reported car has to get past someone.
    fn watch_approaches(&mut self, from: P, units: usize, now: f64) {
        let spots: Vec<P> = {
            let Some(map) = self.map() else { return };
            // A route that stops short of the gate would put the watchers in the wrong place; the straight line does better.
            let line = map
                .route(from, GATE)
                .filter(|(_, complete)| *complete)
                .map(|(line, _)| line)
                .unwrap_or_else(|| vec![from, GATE]);
            tuning::APPROACH_AT
                .iter()
                .take(units)
                .map(|&back| {
                    let p = back_along(&line, back);
                    map.nearest_road(p, 200.0).map(|(_, q, _)| q).unwrap_or(p)
                })
                .collect()
        };
        for (x, z) in spots {
            let free = (0..self.cops.len())
                .filter(|&i| matches!(self.cops[i].mode, Mode::Patrol))
                .min_by(|a, b| {
                    dist((self.cops[*a].x, self.cops[*a].z), (x, z))
                        .total_cmp(&dist((self.cops[*b].x, self.cops[*b].z), (x, z)))
                });
            if let Some(i) = free {
                self.cops[i].mode = Mode::Watch {
                    x,
                    z,
                    until: now + tuning::APPROACH_WATCH,
                };
            }
        }
        if units > 0 {
            self.notice(
                Audience::Cops,
                "Dispatch: units are moving to watch the roads into the port",
            );
        }
    }

    /// Why this player cannot put their car back on the road right now, if they cannot.
    pub fn respawn_refusal(&self, user: &str, now: f64) -> Option<&'static str> {
        let p = self.players.get(user)?;
        let Place::Seat { vehicle, driver: true } = p.place else {
            return Some("Only the driver can put the car back on the road");
        };
        let v = &self.vehicles[vehicle];
        if v.damage.disabled() {
            return Some("This car is finished");
        }
        if now < p.respawn_at {
            return Some("The car was just put back. Give it a moment");
        }
        if v.s.abs() > tuning::RESPAWN_STOPPED {
            return Some("Stop the car first");
        }
        if p.role == Some(Role::Thief) {
            if self.pursuit.active() {
                return Some("Not while police are after you");
            }
            if self
                .police()
                .iter()
                .any(|c| dist(c.0, (v.x, v.z)) < tuning::RESPAWN_CLEAR)
            {
                return Some("Police are too close");
            }
        }
        None
    }

    /// Puts a stopped car on the nearest road, facing the way its driver is headed. A crew pays in clock and heat.
    fn respawn(&mut self, user: &str, now: f64) -> Result<(), &'static str> {
        if let Some(why) = self.respawn_refusal(user, now) {
            return Err(why);
        }
        let p = self.players.get(user).ok_or("Join first")?;
        let Place::Seat { vehicle, .. } = p.place else {
            return Err("Only the driver can put the car back on the road");
        };
        let thief = p.role == Some(Role::Thief);
        let v = &self.vehicles[vehicle];
        let at = (v.x, v.z);
        let goal = if !thief {
            (at.0 + v.h.sin() * 100.0, at.1 - v.h.cos() * 100.0)
        } else if self.stolen().is_some() {
            GATE
        } else {
            let towns = self.contract.iter().flat_map(|c| c.towns.iter());
            towns
                .map(|&t| self.frame.to_world(TOWNS[t].centre.into()))
                .min_by(|a, b| dist(*a, at).total_cmp(&dist(*b, at)))
                .unwrap_or(GATE)
        };
        let (spot, h) = {
            let map = self.map().ok_or("The map is still loading")?;
            let (seg, q, _) = map
                .nearest_road(at, tuning::RESPAWN_REACH)
                .ok_or("There is no road near enough")?;
            let s = &map.segs[seg];
            // The way the route leaves this spot, else whichever way along the road points at the goal.
            let ahead = map
                .route(q, goal)
                .and_then(|(line, _)| line.get(1).copied())
                .filter(|next| dist(*next, q) > 1.0)
                .unwrap_or(goal);
            let (mut dx, mut dz) = (s.b.0 - s.a.0, s.b.1 - s.a.1);
            if dx * (ahead.0 - q.0) + dz * (ahead.1 - q.1) < 0.0 {
                (dx, dz) = (-dx, -dz);
            }
            let len = dx.hypot(dz).max(0.01);
            let lane = s.half * 0.45;
            ((q.0 - dz / len * lane, q.1 + dx / len * lane), heading(dx, dz))
        };
        let v = &mut self.vehicles[vehicle];
        (v.x, v.z, v.h, v.s) = (spot.0, spot.1, h, 0.0);
        v.prev = spot;
        if thief {
            v.heat.add(tuning::RESPAWN_HEAT);
            if let Phase::Running { ends, .. } = &mut self.phase {
                *ends -= tuning::RESPAWN_CLOCK;
            }
        }
        self.players.get_mut(user).unwrap().respawn_at = now + tuning::RESPAWN_EVERY;
        self.say(
            Audience::All,
            What::Correction {
                vehicle: Some(vehicle),
                user: None,
                x: spot.0,
                z: spot.1,
                h,
            },
        );
        Ok(())
    }

    fn deploy_spike(&mut self, user: &str, now: f64) -> Result<(), &'static str> {
        if self.role(user) != Some(Role::Cop) {
            return Err("Only cops carry spikes");
        }
        let p = self.players.get(user).unwrap();
        if p.spikes_left == 0 {
            return Err("No spike strips left");
        }
        let (x, z, h) = match p.place {
            Place::Seat { vehicle, .. } => {
                let v = &self.vehicles[vehicle];
                (v.x - v.h.sin() * 6.0, v.z + v.h.cos() * 6.0, v.h)
            }
            Place::Foot => (p.foot.x, p.foot.z, p.foot.h),
        };
        let (rx, rz) = (h.cos() * 5.0, h.sin() * 5.0);
        let id = self.id();
        self.spikes.push(Spike {
            id,
            a: (x - rx, z - rz),
            b: (x + rx, z + rz),
            until: now + 120.0,
        });
        self.players.get_mut(user).unwrap().spikes_left -= 1;
        self.ping(PingKind::Radio, x, z, "Spikes down", now, Some(user.to_string()));
        Ok(())
    }

    fn ping_from(
        &mut self,
        user: &str,
        kind: PingKind,
        x: f64,
        z: f64,
        text: String,
        now: f64,
    ) -> Result<(), &'static str> {
        let role = self.role(user).ok_or("Pick a side first")?;
        let ok = match role {
            Role::Thief => matches!(kind, PingKind::Mark | PingKind::Pickup | PingKind::Danger),
            Role::Cop => kind == PingKind::Radio,
        };
        if !ok || !x.is_finite() || !z.is_finite() {
            return Err("You cannot send that");
        }
        let text: String = text.chars().take(40).collect();
        self.ping(kind, x, z, &text, now, Some(user.to_string()));
        Ok(())
    }

    fn ping(&mut self, kind: PingKind, x: f64, z: f64, text: &str, now: f64, by: Option<String>) {
        let id = self.id();
        self.pings.push(Ping {
            id,
            kind,
            x,
            z,
            text: text.to_string(),
            at: now,
            by,
        });
        if self.pings.len() > 24 {
            self.pings.remove(0);
        }
    }

    /// Sends the nearest AI cops to look at a spot.
    fn dispatch(&mut self, x: f64, z: f64, how_many: usize) {
        let mut order: Vec<usize> = (0..self.cops.len())
            .filter(|&i| !matches!(self.cops[i].mode, Mode::Chase | Mode::Block { .. } | Mode::Watch { .. }))
            .collect();
        order.sort_by(|a, b| {
            dist((self.cops[*a].x, self.cops[*a].z), (x, z))
                .total_cmp(&dist((self.cops[*b].x, self.cops[*b].z), (x, z)))
        });
        for i in order.into_iter().take(how_many) {
            self.cops[i].mode = Mode::Respond { x, z };
            self.cops[i].siren = false;
        }
    }

    fn noise(&mut self, x: f64, z: f64) {
        let houses = self.map().map(|m| m.buildings_near((x, z), 30.0).len()).unwrap_or(0);
        if houses > 0 {
            self.say(Audience::All, What::Bark { x, z });
            if self.rng.random_bool(0.25) {
                self.witness(x, z, 0.0);
            }
        }
    }

    fn witness(&mut self, x: f64, z: f64, now: f64) {
        if self.witness_seen && now > 0.0 && self.rng.random_bool(0.6) {
            return;
        }
        self.witness_seen = true;
        self.stats.witnesses += 1;
        let (ox, oz) = (self.rng.random_range(-90.0..90.0), self.rng.random_range(-90.0..90.0));
        self.ping(
            PingKind::Witness,
            x + ox,
            z + oz,
            "A neighbour reports someone at the cars",
            now,
            None,
        );
        self.dispatch(x + ox, z + oz, 2);
        self.notice(Audience::Thieves, "A light came on. Someone saw you");
        if self.vehicles.iter().any(|v| v.kind == Kind::Stolen) {
            self.report_at = Some(self.report_at.map_or(now + 20.0, |r| r.min(now + 20.0)));
        }
    }

    /// The stolen car that counts: the one the crew is in, else the latest that still drives, else the latest.
    fn stolen(&self) -> Option<usize> {
        let latest = |keep: &dyn Fn(&Vehicle) -> bool| {
            self.vehicles
                .iter()
                .filter(|v| v.kind == Kind::Stolen && keep(v))
                .max_by(|a, b| a.taken_at.total_cmp(&b.taken_at))
                .map(|v| v.id)
        };
        latest(&|v| v.driver.is_some() || !v.riders.is_empty())
            .or_else(|| latest(&|v| !v.damage.disabled()))
            .or_else(|| latest(&|_| true))
    }

    /// The car cops are after: the stolen one once it moves with the crew, else whatever the crew drives.
    fn target(&self) -> Option<usize> {
        let stolen = self.stolen();
        let driven = self
            .vehicles
            .iter()
            .position(|v| matches!(v.kind, Kind::Crew | Kind::Stolen) && v.driver.is_some());
        match (stolen, driven) {
            (Some(s), Some(d)) if self.vehicles[d].kind == Kind::Crew && self.vehicles[s].driver.is_none() => Some(d),
            (Some(s), _) => Some(s),
            (None, d) => d,
        }
    }

    /// Every police position: AI cars, player cruisers with a driver, and cops on foot.
    fn police(&self) -> Vec<(P, f64, bool, f64)> {
        let mut out: Vec<(P, f64, bool, f64)> = self.cops.iter().map(|c| ((c.x, c.z), c.h, false, c.speed)).collect();
        for v in &self.vehicles {
            if v.kind == Kind::Cruiser && v.driver.is_some() {
                out.push(((v.x, v.z), v.h, v.spotlight, v.s));
            }
        }
        for p in self.players.values() {
            if p.role == Some(Role::Cop) && p.place == Place::Foot {
                out.push(((p.foot.x, p.foot.z), p.foot.h, p.foot.flash, p.foot.s));
            }
        }
        out
    }

    pub fn tick(&mut self, now: f64, dt: f64) {
        match self.phase {
            Phase::Loading { since } => {
                let ready = self.loader.as_ref().is_some_and(|l| l.settled() && l.roads_settled());
                if ready || now - since > 25.0 {
                    self.spawn(now);
                    if let (Some(l), Some(c)) = (&self.loader, &self.contract) {
                        for &t in &c.towns {
                            l.want_line(GATE, self.frame.to_world(TOWNS[t].centre.into()));
                        }
                    }
                }
            }
            Phase::Running { started, ends } => {
                self.run(now, dt, started);
                if now >= ends && self.running() {
                    self.end(Outcome2::Timeout, Ending::Timeout, now, started);
                }
            }
            _ => {}
        }
    }

    fn run(&mut self, now: f64, dt: f64, started: f64) {
        self.pings.retain(|p| now - p.at < PING_FOR);
        self.spikes.retain(|s| now < s.until);
        if now >= self.want_at {
            self.want_at = now + 2.0;
            if let Some(l) = &self.loader {
                for v in self.vehicles.iter().filter(|v| v.driver.is_some()) {
                    l.want_around(v.x, v.z, 1);
                }
                for p in self
                    .players
                    .values()
                    .filter(|p| p.place == Place::Foot && p.role.is_some())
                {
                    l.want_around(p.foot.x, p.foot.z, 0);
                }
                for c in &self.cops {
                    l.want_around(c.x, c.z, 0);
                }
            }
            self.find_readers();
        }

        self.drive_heat(now, dt);
        self.tip_off(now, started);
        self.reckless(now, dt);
        self.take_tick(now);
        self.witnesses(dt, now);
        if let Some(at) = self.report_at
            && now >= at
            && !self.reported
        {
            self.report(now);
        }
        self.readers_check(now);
        self.police_tick(now, dt);
        self.spikes_check();
        self.breakdowns();
        self.contacts();
        self.flag_check(now, dt);
        self.arrests(now, dt, started);
        self.delivery(now, started);
    }

    fn drive_heat(&mut self, now: f64, dt: f64) {
        let map = self.loader.clone();
        let map = map.as_ref().map(|l| l.map.lock().unwrap());
        for v in self.vehicles.iter_mut() {
            if v.driver.is_none() && v.kind != Kind::Cruiser {
                v.s *= 0.5;
            }
            v.damage.tick(dt, v.s.abs());
            if !matches!(v.kind, Kind::Crew | Kind::Stolen) {
                continue;
            }
            let (limit, junction) = map
                .as_ref()
                .and_then(|m| {
                    let (seg, _, _) = m.nearest_road((v.x, v.z), 25.0)?;
                    let s = &m.segs[seg];
                    let near = [s.from, s.to]
                        .into_iter()
                        .find(|n| m.edges[*n].len() >= 3 && dist(m.nodes[*n], (v.x, v.z)) < 7.0);
                    Some((s.class.limit(), near))
                })
                .unwrap_or((RoadClass::Minor.limit(), None));
            let ran = match junction {
                Some(n) if v.junction != Some(n) => {
                    v.junction = Some(n);
                    heat::runs_junction(v.s, limit)
                }
                Some(_) => false,
                None => {
                    v.junction = None;
                    false
                }
            };
            let sample = heat::Sample {
                speed: v.s.abs(),
                limit,
                lights: v.lights,
                ran_junction: ran,
                impact: 0.0,
                horn: std::mem::take(&mut v.horn),
                alarm: false,
            };
            v.limit = limit;
            if let Some(why) = heat::cause(&sample) {
                v.heat_why = Some((why, now + HEAT_WHY_FOR));
            }
            v.heat.step(sample, dt);
            self.stats.peak_heat = self.stats.peak_heat.max(v.heat.value);
        }
    }

    fn take_tick(&mut self, now: f64) {
        let assist = self.assist();
        let Some(take) = self.take.as_mut() else { return };
        let out = take.tick(now, assist);
        let car = take.car;
        let thief = take.thief.clone();
        let due = take.witness_due();
        if let Some(w) = due
            && now >= w
            && !self.witness_seen
        {
            let (x, z) = (self.vehicles[car].x, self.vehicles[car].z);
            self.ping(PingKind::Alarm, x, z, "A car alarm is going off", now, None);
            self.witness(x, z, now);
        }
        if self.players.get(&thief).is_none_or(|p| {
            p.arrested
                || p.place != Place::Foot
                || dist((p.foot.x, p.foot.z), (self.vehicles[car].x, self.vehicles[car].z)) > 6.0
        }) {
            self.take = None;
            return;
        }
        self.after_take(out, now);
        if now >= self.warn_at {
            self.warn_at = now + 2.0;
            let at = (self.vehicles[car].x, self.vehicles[car].z);
            let lookout = self.assist() > 1.0;
            if lookout
                && let Some(d) = self.police().iter().map(|c| dist(c.0, at)).min_by(f64::total_cmp)
                && d < LOOKOUT_WARN
            {
                self.notice(Audience::Thieves, format!("Lookout: police {} m away", d.round()));
            }
        }
    }

    fn witnesses(&mut self, dt: f64, now: f64) {
        let Some(loader) = self.loader.clone() else { return };
        let mut rolls: Vec<(f64, f64, f64, bool)> = Vec::new();
        {
            let map = loader.map.lock().unwrap();
            for (id, p) in &self.players {
                if p.role != Some(Role::Thief) || p.place != Place::Foot || p.arrested {
                    continue;
                }
                let at = (p.foot.x, p.foot.z);
                let houses = map.buildings_near(at, 25.0).len();
                if houses == 0 {
                    continue;
                }
                let dark = map.lamp_distance(at, 40.0) > 16.0;
                let stance = match p.foot.stance {
                    Stance::Run => 2.4,
                    Stance::Walk => 1.0,
                    Stance::Crouch => 0.35,
                };
                let taking = self
                    .take
                    .as_ref()
                    .filter(|t| t.thief == *id)
                    .map(|t| 1.5 + t.noise as f64 * 0.4)
                    .unwrap_or(1.0);
                let rate = 0.0035
                    * (houses.min(4) as f64 / 4.0)
                    * if dark { 0.45 } else { 1.6 }
                    * stance
                    * if p.foot.flash { 2.2 } else { 1.0 }
                    * taking;
                let near_door = map.buildings_near(at, 11.0).len() > 0;
                rolls.push((at.0, at.1, rate, near_door && p.foot.stance != Stance::Crouch));
            }
        }
        for (x, z, rate, porch) in rolls {
            if porch && self.rng.random_bool((0.25 * dt).min(1.0)) {
                self.say(Audience::All, What::PorchLight { x, z });
            }
            if self.rng.random_bool((rate * dt).min(1.0)) {
                self.witness(x, z, now);
            }
        }
        let barking: Vec<P> = self
            .players
            .values()
            .filter(|p| {
                p.role == Some(Role::Thief) && p.place == Place::Foot && p.foot.stance == Stance::Run && p.foot.s > 3.0
            })
            .map(|p| (p.foot.x, p.foot.z))
            .collect();
        for (x, z) in barking {
            if self.rng.random_bool((0.08 * dt).min(1.0)) {
                self.noise(x, z);
            }
        }
    }

    pub fn description(&self) -> Option<String> {
        self.stolen().map(|id| self.describe(&self.vehicles[id]))
    }

    fn describe(&self, v: &Vehicle) -> String {
        let damaged = if v.damage.visibly_damaged() {
            ", visibly damaged"
        } else {
            ""
        };
        format!("{} {}{}", v.colour.group().label(), v.class.label(), damaged)
    }

    fn report(&mut self, now: f64) {
        self.reported = true;
        let Some((x, z)) = self.stolen_from else { return };
        let (ox, oz) = (
            self.rng.random_range(-150.0..150.0),
            self.rng.random_range(-150.0..150.0),
        );
        let text = format!("Stolen: {}", self.description().unwrap_or_default());
        self.ping(PingKind::Report, x + ox, z + oz, &text, now, None);
        let watchers = tuning::APPROACH_AT.len().min(self.cops.len() / 2);
        self.dispatch(x + ox, z + oz, self.cops.len().saturating_sub(watchers).min(3));
        self.watch_approaches((x, z), watchers, now);
        self.notice(Audience::Cops, text);
        self.notice(
            Audience::Thieves,
            "The owner called it in. Police have a description and will watch the roads into the port",
        );
    }

    fn find_readers(&mut self) {
        let Some(loader) = self.loader.clone() else { return };
        let map = loader.map.lock().unwrap();
        for n in &map.named[self.readers_from..] {
            let watched = n
                .refs
                .split(';')
                .any(|r| WATCHED.contains(&format!("{} {}", n.network, r.trim()).as_str()));
            if !watched {
                continue;
            }
            let mid = ((n.a.0 + n.b.0) / 2.0, (n.a.1 + n.b.1) / 2.0);
            if self.readers.iter().all(|r| dist(*r, mid) > 1500.0) {
                self.readers.push(mid);
                self.world_version += 1;
            }
        }
        self.readers_from = map.named.len();
    }

    fn readers_check(&mut self, now: f64) {
        if !self.reported {
            return;
        }
        let Some(v) = self.vehicles.iter().find(|v| v.kind == Kind::Stolen && v.s.abs() > 3.0) else {
            return;
        };
        let (x, z, h) = (v.x, v.z, v.h);
        let hit = self.readers.iter().any(|r| dist(*r, (x, z)) < READER_RANGE);
        let recently = self
            .pings
            .iter()
            .any(|p| p.kind == PingKind::Reader && now - p.at < 20.0);
        if hit && !recently {
            self.stats.plate_hits += 1;
            let dir = compass(h);
            self.ping(
                PingKind::Reader,
                x,
                z,
                &format!("Plate reader hit, heading {dir}"),
                now,
                None,
            );
            self.dispatch(x + h.sin() * 400.0, z - h.cos() * 400.0, 2);
        }
    }

    fn police_tick(&mut self, now: f64, dt: f64) {
        let Some(loader) = self.loader.clone() else { return };
        let target = self.target();
        let tpose = target.map(|t| {
            let v = &self.vehicles[t];
            Target {
                x: v.x,
                z: v.z,
                h: v.h,
                speed: v.s,
            }
        });
        let hot = target.is_some_and(|t| {
            let v = &self.vehicles[t];
            (self.reported && v.kind == Kind::Stolen)
                || v.heat.suspicious()
                || v.damage.visibly_damaged() && self.reported
        });
        let map = loader.map.lock().unwrap();
        let mut seen: Option<P> = None;
        if let Some(t) = tpose {
            for c in &self.cops {
                let watching = c.watching() && c.sees(&map, (t.x, t.z), tuning::WATCH_SIGHT, std::f64::consts::PI);
                if watching || c.sees(&map, (t.x, t.z), ai::SIGHT, ai::CONE) {
                    seen = Some((t.x, t.z));
                }
            }
            for (at, h, spot, _) in self.police().into_iter().skip(self.cops.len()) {
                let probe = Cop::new(String::new(), &Map::default(), at);
                let mut probe = probe;
                probe.x = at.0;
                probe.z = at.1;
                probe.h = h;
                let (range, cone) = if spot {
                    (SPOTLIGHT_SIGHT, SPOTLIGHT_CONE)
                } else {
                    (COP_SIGHT, ai::CONE)
                };
                if probe.sees(&map, (t.x, t.z), range, cone)
                    || (spot && probe.sees(&map, (t.x, t.z), COP_SIGHT, ai::CONE))
                {
                    seen = Some((t.x, t.z));
                }
            }
        }
        let started = self.pursuit.update(now, seen, hot);
        let lost = !self.pursuit.active();
        let mut events = Vec::new();
        if started {
            self.stats.pursuits += 1;
            events.push(What::Pursuit { started: true });
            if let Some(t) = tpose {
                let mut order: Vec<usize> = (0..self.cops.len()).collect();
                order.sort_by(|a, b| {
                    dist((self.cops[*a].x, self.cops[*a].z), (t.x, t.z))
                        .total_cmp(&dist((self.cops[*b].x, self.cops[*b].z), (t.x, t.z)))
                });
                for (rank, i) in order.into_iter().enumerate() {
                    let d = dist((self.cops[i].x, self.cops[i].z), (t.x, t.z));
                    if rank < 2 {
                        self.cops[i].mode = Mode::Chase;
                        self.cops[i].siren = true;
                    } else if d < 2500.0 {
                        self.cops[i].mode = Mode::Respond { x: t.x, z: t.z };
                        self.cops[i].siren = true;
                    }
                }
            }
        }
        if lost {
            let last = self.pursuit.last_known;
            for c in &mut self.cops {
                if c.mode == Mode::Chase || matches!(c.mode, Mode::Block { .. }) {
                    c.mode = match last {
                        Some((x, z)) if matches!(self.pursuit.phase, Chase::Search { .. }) => Mode::Respond { x, z },
                        _ => Mode::Patrol,
                    };
                    c.siren = matches!(self.pursuit.phase, Chase::Search { .. });
                }
            }
        }
        let chasing = self.pursuit.chasing();
        for c in &mut self.cops {
            if matches!(c.mode, Mode::Watch { until, .. } if now >= until) {
                c.mode = Mode::Patrol;
            }
            let t = if c.mode == Mode::Chase { tpose } else { None };
            c.step(&map, dt, t, &mut self.rng);
        }
        if chasing && let Some(t) = tpose {
            // Spikes laid well ahead of the car, now and then.
            if now - self.spike_at > 45.0 && t.speed > 12.0 && self.spikes.len() < 3 {
                if let Some((a, b)) = ai::spike_ahead(&map, t, 380.0) {
                    self.spike_at = now;
                    let id = self.next_id + 1;
                    self.next_id = id;
                    self.spikes.push(Spike {
                        id,
                        a,
                        b,
                        until: now + 90.0,
                    });
                }
            }
            // Ramps blocked when the car is on a fast road.
            let fast = map
                .nearest_road((t.x, t.z), 20.0)
                .is_some_and(|(s, _, _)| map.segs[s].class.major());
            if fast && now - self.block_at > 90.0 {
                if let Some((p, h)) = ai::ramp_ahead(&map, t, 1500.0) {
                    self.block_at = now;
                    let mut free: Vec<usize> = (0..self.cops.len())
                        .filter(|&i| self.cops[i].mode != Mode::Chase)
                        .collect();
                    free.sort_by(|a, b| {
                        dist((self.cops[*a].x, self.cops[*a].z), p)
                            .total_cmp(&dist((self.cops[*b].x, self.cops[*b].z), p))
                    });
                    for (k, i) in free.into_iter().take(2).enumerate() {
                        let off = if k == 0 { -2.6 } else { 2.6 };
                        self.cops[i].mode = Mode::Block {
                            x: p.0 + h.sin() * off,
                            z: p.1 - h.cos() * off,
                            h,
                        };
                        self.cops[i].siren = true;
                    }
                    events.push(What::Notice {
                        text: "Dispatch: units blocking the ramp ahead".into(),
                    });
                }
            }
            // A spin-out from the rear quarter.
            if let Some(target) = target {
                for c in &mut self.cops {
                    if c.mode == Mode::Chase
                        && now >= c.pit_ready
                        && now >= self.spin_at + tuning::SPIN_EVERY
                        && let Some(side) = c.pit_position(t)
                    {
                        c.pit_ready = now + tuning::SPIN_EVERY_UNIT;
                        self.spin_at = now;
                        self.stats.spin_outs += 1;
                        self.vehicles[target].damage.hit(side, -0.3, 11.0);
                        events.push(What::Spin { vehicle: target, side });
                    }
                }
            }
        }
        drop(map);
        if started && let Some(t) = tpose {
            self.ping(PingKind::Seen, t.x, t.z, "Units in pursuit", now, None);
        }
        for e in events {
            let to = match e {
                What::Notice { .. } => Audience::Cops,
                _ => Audience::All,
            };
            self.say(to, e);
        }
    }

    fn spikes_check(&mut self) {
        let mut hits = Vec::new();
        for v in self.vehicles.iter_mut() {
            if v.driver.is_none() || v.kind == Kind::Cruiser {
                continue;
            }
            for s in &self.spikes {
                if ai::crossed(v.prev, (v.x, v.z), (s.a, s.b)) {
                    let all = v.s.abs() > 8.0;
                    v.damage.spike(true, all);
                    hits.push((v.id, all));
                }
            }
            v.prev = (v.x, v.z);
        }
        for (id, all) in hits {
            self.stats.spikes_hit += 1;
            self.say(Audience::All, What::Spiked { vehicle: id });
            self.notice(
                Audience::Thieves,
                if all {
                    format!(
                        "Spikes. Every tyre is flat. The fronts last about {} seconds of driving and the car about {}",
                        tuning::FRONT_RIM_AFTER as u32,
                        tuning::REAR_RIM_AFTER as u32
                    )
                } else {
                    "Spikes. The front tyres are flat. It will limp, but slower".to_string()
                },
            );
            self.notice(Audience::Cops, "A car ran over the spikes");
        }
    }

    /// Tells both sides once when a crew or stolen car can no longer drive.
    fn breakdowns(&mut self) {
        let finished: Vec<Kind> = self
            .vehicles
            .iter_mut()
            .filter(|v| matches!(v.kind, Kind::Crew | Kind::Stolen) && v.damage.disabled() && !v.told_finished)
            .map(|v| {
                v.told_finished = true;
                v.kind
            })
            .collect();
        for kind in finished {
            if kind == Kind::Stolen {
                self.notice(
                    Audience::Thieves,
                    "This car is finished. Get out before they reach it and take another",
                );
                self.notice(Audience::Cops, "The stolen car is disabled. Move in before they run");
            } else {
                self.notice(Audience::Thieves, "The crew car is finished. Go on foot");
            }
        }
    }

    fn contacts(&mut self) {
        let Some(t) = self.target() else { return };
        let (tx, tz, th, ts) = {
            let v = &self.vehicles[t];
            (v.x, v.z, v.h, v.s)
        };
        let police: Vec<(P, f64, f64)> = self.police().into_iter().map(|(p, h, _, s)| (p, h, s)).collect();
        for (p, h, s) in police {
            let d = dist(p, (tx, tz));
            if d < 3.4 {
                let (vx, vz) = (th.sin() * ts - h.sin() * s, -th.cos() * ts + h.cos() * s);
                let closing = vx.hypot(vz);
                if closing > 5.0 {
                    let (dx, dz) = (p.0 - tx, p.1 - tz);
                    let (lx, lz) = (dx * th.cos() + dz * th.sin(), dx * th.sin() - dz * th.cos());
                    self.vehicles[t].damage.hit(lx, lz, closing * 0.5);
                    self.vehicles[t].heat.add(4.0);
                }
            }
        }
    }

    fn flag_check(&mut self, now: f64, dt: f64) {
        let mut flagged = Vec::new();
        for v in self.vehicles.iter_mut() {
            if !matches!(v.kind, Kind::Stolen | Kind::Crew) {
                continue;
            }
            if v.driver.is_none() && v.s.abs() < 0.5 {
                v.stopped_for += dt;
            } else {
                v.stopped_for = 0.0;
                v.flagged = false;
            }
            let hot = v.heat.value > 30.0 || (v.kind == Kind::Stolen && self.reported);
            if hot && v.stopped_for > 90.0 && !v.flagged {
                v.flagged = true;
                flagged.push((v.x, v.z));
            }
        }
        for (x, z) in flagged {
            self.ping(
                PingKind::Flagged,
                x,
                z,
                "A parked car matching a report was flagged",
                now,
                None,
            );
            self.dispatch(x, z, 2);
        }
    }

    fn arrests(&mut self, now: f64, dt: f64, started: f64) {
        let police = self.police();
        if let Some(t) = self.target() {
            let v = &self.vehicles[t];
            let close: Vec<f64> = police.iter().map(|c| dist(c.0, (v.x, v.z))).collect();
            let wanted = self.pursuit.active() || (self.reported && v.kind == Kind::Stolen);
            let boxed = wanted && v.driver.is_some() && arrest::boxed(v.s.abs(), &close);
            let occupied = v.driver.is_some() || !v.riders.is_empty();
            let disabled = occupied && arrest::disabled_with_cop(v.damage.disabled(), &close);
            let boxed_in = self.box_hold.step(boxed, dt, arrest::BOXED_FOR);
            if boxed_in || self.disabled_hold.step(disabled, dt, arrest::DISABLED_FOR) {
                let inside: Vec<String> = v.driver.iter().cloned().chain(v.riders.iter().cloned()).collect();
                for id in inside {
                    if let Some(p) = self.players.get_mut(&id) {
                        p.arrested = true;
                    }
                }
                let ending = if boxed_in { Ending::BoxedIn } else { Ending::Disabled };
                self.end(Outcome2::Arrested, ending, now, started);
                return;
            }
        }
        let cops_on_foot: Vec<P> = self
            .players
            .values()
            .filter(|p| p.role == Some(Role::Cop) && p.place == Place::Foot)
            .map(|p| (p.foot.x, p.foot.z))
            .collect();
        let mut caught = Vec::new();
        for (id, p) in self.players.iter_mut() {
            if p.role != Some(Role::Thief) || p.place != Place::Foot || p.arrested {
                continue;
            }
            let d: Vec<f64> = cops_on_foot.iter().map(|c| dist(*c, (p.foot.x, p.foot.z))).collect();
            if p.caught.step(arrest::caught(&d), dt, arrest::CAUGHT_FOR) {
                p.arrested = true;
                caught.push(id.clone());
            }
        }
        for id in caught {
            self.stats.foot_arrests += 1;
            self.say(Audience::All, What::Arrested { user_id: id });
        }
        let free = self
            .players
            .values()
            .filter(|p| p.role == Some(Role::Thief) && !p.arrested)
            .count();
        if free == 0 && self.count(Role::Thief) > 0 {
            self.end(Outcome2::Arrested, Ending::CaughtOnFoot, now, started);
        }
    }

    fn delivery(&mut self, now: f64, started: f64) {
        let contract = self.contract.clone();
        let at_gate = self
            .vehicles
            .iter()
            .find(|v| {
                v.kind == Kind::Stolen
                    && dist((v.x, v.z), GATE) <= GATE_RADIUS
                    && (v.driver.is_some() || !v.riders.is_empty())
            })
            .map(|v| (v.id, v.class, v.colour));
        if let (Some((id, class, colour)), Some(c)) = (at_gate, contract) {
            if c.matches(class, colour) {
                self.delivered = Some(id);
                self.end(Outcome2::Delivered, Ending::Delivered, now, started);
            } else if !self
                .events
                .iter()
                .any(|e| matches!(&e.what, What::Notice { text } if text.starts_with("The buyer")))
            {
                self.notice(Audience::Thieves, format!("The buyer only wants a {}", c.describe()));
            }
        }
    }

    fn end(&mut self, outcome: Outcome2, ending: Ending, now: f64, started: f64) {
        let car = self.delivered.or_else(|| self.stolen()).map(|id| &self.vehicles[id]);
        let condition = car.map(|v| v.damage.condition()).unwrap_or(0.0);
        let total = self.contract.as_ref().map_or(self.settings.minutes, Contract::minutes) as f64 * 60.0;
        let seconds = now - started;
        let payout = match (outcome, car) {
            (Outcome2::Delivered, Some(v)) => damage::payout(
                (v.class.value() as f64 * v.tier.value_factor()) as i64,
                condition,
                1.0 - seconds / total,
                self.stats.peak_heat,
            ),
            _ => 0,
        };
        let results = Results {
            outcome,
            ending,
            payout,
            condition,
            seconds,
            stats: self.stats.clone(),
            thieves: self.thieves(),
            cops: self.cop_players(),
            car: car.map(|v| self.describe(v)),
        };
        self.phase = Phase::Ended { results };
        self.take = None;
        self.say(Audience::All, What::Ended { outcome });
    }

    /// The heat of the car cops would be after, for the crew's meter.
    pub fn crew_heat(&self) -> f64 {
        self.target().map(|t| self.vehicles[t].heat.value).unwrap_or(0.0)
    }

    /// The speed limit where that car is, and what is building its heat right now.
    pub fn crew_driving(&self, now: f64) -> (f64, Option<&'static str>) {
        match self.target().map(|t| &self.vehicles[t]) {
            Some(v) => (
                v.limit,
                v.heat_why.filter(|(_, until)| now < *until).map(|(why, _)| why),
            ),
            None => (RoadClass::Minor.limit(), None),
        }
    }

    /// The towns police were told to expect a crew in, once dispatch has said so.
    pub fn tip(&self) -> Option<&[usize]> {
        self.tip_told.then_some(&self.tip[..])
    }

    pub fn spikes_left(&self, user: &str) -> u8 {
        self.players.get(user).map_or(0, |p| p.spikes_left)
    }

    pub fn handling(&self, vehicle: usize) -> Option<Handling> {
        self.vehicles.get(vehicle).map(|v| v.damage.handling())
    }

    pub fn time_left(&self, now: f64) -> f64 {
        match self.phase {
            Phase::Running { ends, .. } => (ends - now).max(0.0),
            _ => 0.0,
        }
    }

    /// The suggested way between two points, when the host left routes on,
    /// and whether it reaches by road. A way that does not yet loads the
    /// tiles between, so asking again later finds it.
    pub fn route(&self, from: P, to: P) -> Option<(Vec<P>, bool)> {
        let finite = |p: P| p.0.is_finite() && p.1.is_finite();
        if !self.settings.route || !self.running() || !finite(from) || !finite(to) {
            return None;
        }
        let found = self.map()?.route(from, to);
        if found.as_ref().is_none_or(|(_, complete)| !complete)
            && let Some(l) = &self.loader
        {
            l.want_line(from, to);
        }
        found
    }

    pub fn loader_frame(&self) -> Frame {
        self.frame
    }

    pub fn port(&self) -> LatLon {
        PORT.into()
    }
}

/// Curbside and driveway spots along a town's side streets, next to houses.
pub fn parking_spots(map: &Map, centre: P, radius: f64, rng: &mut impl Rng) -> Vec<(P, f64, bool)> {
    let mut out: Vec<(P, f64, bool)> = Vec::new();
    for s in &map.segs {
        if s.class != RoadClass::Minor {
            continue;
        }
        let mid = ((s.a.0 + s.b.0) / 2.0, (s.a.1 + s.b.1) / 2.0);
        if dist(mid, centre) > radius {
            continue;
        }
        let len = dist(s.a, s.b);
        let (dx, dz) = ((s.b.0 - s.a.0) / len.max(0.01), (s.b.1 - s.a.1) / len.max(0.01));
        let mut t = rng.random_range(5.0..30.0);
        while t < len - 4.0 && out.len() < 90 {
            let side = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
            let on = (s.a.0 + dx * t, s.a.1 + dz * t);
            let curb = (on.0 - dz * (s.half + 1.4) * side, on.1 + dx * (s.half + 1.4) * side);
            let houses = map.buildings_near(curb, 22.0);
            if let Some(&b) = houses.first() {
                let house = map.buildings[b].centre;
                let driveway = rng.random_bool(0.45) && dist(house, curb) > 10.0;
                let (at, h, drive) = if driveway {
                    let toward = (
                        (house.0 - curb.0) / dist(house, curb),
                        (house.1 - curb.1) / dist(house, curb),
                    );
                    (
                        (curb.0 + toward.0 * 5.0, curb.1 + toward.1 * 5.0),
                        heading(toward.0, toward.1),
                        true,
                    )
                } else {
                    (curb, heading(dx * side, dz * side), false)
                };
                if out.iter().all(|o| dist(o.0, at) > 7.0) {
                    out.push((at, h, drive));
                }
            }
            t += rng.random_range(30.0..55.0);
        }
    }
    out
}

pub use rules::Difficulty;

#[cfg(test)]
mod tests {
    use super::super::mvt::{
        decode,
        testing::{V, tile},
    };
    use super::*;

    /// A street grid around the port origin, every 256 tile units, with a row of houses.
    fn heist() -> Heist {
        let mut h = Heist::new(true, 7);
        let (tx, ty) = h.frame.tile_at(0.0, 0.0);
        let mut roads = Vec::new();
        for i in 0..=16 {
            let c = (i * 256) as i64;
            let along: Vec<i64> = (0..=16).flat_map(|j| [c, j * 256]).collect();
            let across: Vec<i64> = (0..=16).flat_map(|j| [j * 256, c]).collect();
            roads.push((2, vec![("class", V::S("minor"))], vec![along]));
            roads.push((2, vec![("class", V::S("minor"))], vec![across]));
        }
        let houses: Vec<(u32, Vec<(&str, V)>, Vec<Vec<i64>>)> = (0..10)
            .map(|k| {
                let x = 40 + k * 22;
                (3, vec![], vec![vec![x, 280, x + 12, 280, x + 12, 296, x, 296, x, 280]])
            })
            .collect();
        let buf = tile(&[("transportation", roads), ("building", houses)]);
        let mut map = Map::default();
        map.add_tile(&h.frame, tx, ty, &decode(&buf, &[]));
        h.loader = Some(Loader::offline(h.frame, map));
        for (id, role) in [("ana", Role::Thief), ("ben", Role::Thief), ("cop", Role::Cop)] {
            h.join(id, id);
            h.players.get_mut(id).unwrap().role = Some(role);
        }
        h.contract = Some(Contract {
            class: Class::Suv,
            shade: rules::Shade::Dark,
            towns: vec![0, 1],
        });
        h.spawn(0.0);
        h.cops.clear();
        h
    }

    fn parked(h: &mut Heist, at: P, class: Class, colour: Colour) -> usize {
        h.vehicle(Kind::Parked, class, colour, Tier(1), at, 0.0)
    }

    fn step(h: &mut Heist, from: f64, secs: f64) -> f64 {
        let mut t = from;
        while t < from + secs {
            t += 0.1;
            h.tick(t, 0.1);
        }
        t
    }

    /// Puts someone on foot at a spot, as if they had walked there.
    fn walk(h: &mut Heist, who: &str, at: P, _now: f64) {
        let p = h.players.get_mut(who).unwrap();
        p.foot.x = at.0;
        p.foot.z = at.1;
    }

    #[test]
    fn a_step_too_far_on_foot_is_refused() {
        let mut h = heist();
        h.handle("ben", false, Msg::Exit, 1.0).unwrap();
        let start = (h.players["ben"].foot.x, h.players["ben"].foot.z);
        h.handle(
            "ben",
            false,
            Msg::Foot {
                foot: Foot {
                    x: start.0 + 1.0,
                    z: start.1,
                    s: 1.5,
                    ..Foot::default()
                },
            },
            1.5,
        )
        .unwrap();
        assert_eq!(h.players["ben"].foot.x, start.0 + 1.0);
        h.handle(
            "ben",
            false,
            Msg::Foot {
                foot: Foot {
                    x: start.0 + 90.0,
                    z: start.1,
                    ..Foot::default()
                },
            },
            2.0,
        )
        .unwrap();
        assert_eq!(h.players["ben"].foot.x, start.0 + 1.0);
        let named = h.events.iter().rev().find_map(|e| match &e.what {
            What::Correction {
                vehicle: None, user, ..
            } => Some(user.clone()),
            _ => None,
        });
        assert_eq!(named, Some(Some("ben".to_string())), "only ben snaps back");
    }

    fn outcome(h: &Heist) -> Option<Outcome2> {
        match &h.phase {
            Phase::Ended { results } => Some(results.outcome),
            _ => None,
        }
    }

    fn ending(h: &Heist) -> Option<Ending> {
        match &h.phase {
            Phase::Ended { results } => Some(results.ending),
            _ => None,
        }
    }

    #[test]
    fn the_crew_starts_together_in_one_car_and_each_cop_in_a_cruiser() {
        let h = heist();
        let van = h.vehicles.iter().find(|v| v.kind == Kind::Crew).unwrap();
        assert_eq!(van.driver.as_deref(), Some("ana"));
        assert_eq!(van.riders, vec!["ben".to_string()]);
        let cruiser = h.vehicles.iter().find(|v| v.kind == Kind::Cruiser).unwrap();
        assert_eq!(cruiser.owner.as_deref(), Some("cop"));
        assert!(h.running());
    }

    #[test]
    fn a_player_cruiser_starts_clear_of_the_ai_cruiser_at_its_precinct() {
        let mut h = Heist::new(true, 7);
        let base = heist();
        h.loader = base.loader.clone();
        h.contract = base.contract.clone();
        h.join("cop", "cop");
        h.join("ana", "ana");
        h.players.get_mut("cop").unwrap().role = Some(Role::Cop);
        h.players.get_mut("ana").unwrap().role = Some(Role::Thief);
        h.spawn(0.0);
        let cruiser = h.vehicles.iter().find(|v| v.kind == Kind::Cruiser).unwrap();
        for c in &h.cops {
            let gap = dist((c.x, c.z), (cruiser.x, cruiser.z));
            assert!(gap > 8.0, "{gap} m");
        }
    }

    #[test]
    fn a_smash_that_turns_up_a_spare_key_still_shows_on_the_car() {
        let mut found = false;
        for seed in 0..2000 {
            let mut h = heist();
            h.rng = StdRng::seed_from_u64(seed);
            let car = parked(&mut h, (60.0, 60.0), Class::Suv, Colour::Black);
            h.handle("ben", false, Msg::Exit, 1.0).unwrap();
            walk(&mut h, "ben", (61.0, 60.0), 1.0);
            h.handle("ben", false, Msg::TakeStart { vehicle: car }, 1.0).unwrap();
            h.handle("ben", false, Msg::TakeChoose { entry: Entry::Window }, 1.0)
                .unwrap();
            assert!(h.vehicles[car].damage.window_broken, "seed {seed}");
            if h.vehicles[car].kind == Kind::Stolen {
                found = true;
                break;
            }
        }
        assert!(found, "no seed turned up a spare key");
    }

    #[test]
    fn a_take_on_foot_then_a_report_and_a_pickup_by_the_crew_car() {
        let mut h = heist();
        let car = parked(&mut h, (60.0, 60.0), Class::Suv, Colour::Black);
        let mut now = 1.0;
        h.handle("ben", false, Msg::Exit, now).unwrap();
        walk(&mut h, "ben", (61.0, 60.0), now);
        assert!(
            h.handle(
                "ben",
                false,
                Msg::Enter {
                    vehicle: car,
                    driver: true
                },
                now
            )
            .is_err(),
            "locked"
        );
        h.handle("ben", false, Msg::TakeStart { vehicle: car }, now).unwrap();
        h.handle("ben", false, Msg::TakeChoose { entry: Entry::Window }, now)
            .unwrap();
        assert!(h.vehicles[car].damage.window_broken);
        // Play the start: hold below the band, let go above it.
        let mut t = 0.0;
        while h.take.is_some() && t < 40.0 {
            let hold = match &h.take.as_ref().unwrap().stage {
                take::Stage::Ignition { meter, .. } => meter.needle < meter.centre(t),
                _ => false,
            };
            h.handle("ben", false, Msg::TakeHold { t, hold }, now + t).unwrap();
            t += 0.05;
        }
        now += t;
        assert_eq!(h.vehicles[car].kind, Kind::Stolen);
        assert_eq!(h.vehicles[car].driver.as_deref(), Some("ben"));
        assert!(h.report_at.is_some());
        while !h.reported && now < 400.0 {
            now = step(&mut h, now, 0.5);
        }
        assert!(h.reported);
        assert!(h.description().unwrap().contains("visibly damaged"));
        assert!(h.pings.iter().any(|p| p.kind == PingKind::Report));

        // The van picks a walker up: out, walk over, in as a rider.
        let van = h.vehicles.iter().position(|v| v.kind == Kind::Crew).unwrap();
        let (vx, vz) = (h.vehicles[van].x, h.vehicles[van].z);
        h.handle("ben", false, Msg::Exit, now).unwrap();
        walk(&mut h, "ben", (vx + 1.0, vz), now + 1.0);
        h.handle(
            "ben",
            false,
            Msg::Enter {
                vehicle: van,
                driver: false,
            },
            now + 1.0,
        )
        .unwrap();
        assert_eq!(
            h.players["ben"].place,
            Place::Seat {
                vehicle: van,
                driver: false
            }
        );
    }

    #[test]
    fn a_matching_stolen_car_at_the_gate_is_delivered_and_paid_by_condition() {
        let mut h = heist();
        let car = parked(&mut h, GATE, Class::Suv, Colour::Navy);
        h.vehicles[car].kind = Kind::Stolen;
        h.vehicles[car].driver = Some("ana".into());
        h.vehicles[car].damage.hit(0.0, 1.0, 20.0);
        step(&mut h, 1.0, 0.5);
        assert_eq!(outcome(&h), Some(Outcome2::Delivered));
        let Phase::Ended { results } = &h.phase else { panic!() };
        assert!(results.payout > 0 && results.payout < 14_000, "{}", results.payout);
        assert_eq!(results.winners(), &["ana".to_string(), "ben".to_string()]);
    }

    #[test]
    fn the_wrong_car_at_the_gate_is_turned_away() {
        let mut h = heist();
        let car = parked(&mut h, GATE, Class::Hatch, Colour::White);
        h.vehicles[car].kind = Kind::Stolen;
        h.vehicles[car].driver = Some("ana".into());
        step(&mut h, 1.0, 1.0);
        assert_eq!(outcome(&h), None);
    }

    #[test]
    fn a_reported_car_boxed_in_by_a_cop_is_an_arrest() {
        let mut h = heist();
        let car = parked(&mut h, (300.0, 300.0), Class::Suv, Colour::Black);
        h.vehicles[car].kind = Kind::Stolen;
        h.vehicles[car].driver = Some("ana".into());
        h.reported = true;
        let cruiser = h.vehicles.iter().position(|v| v.kind == Kind::Cruiser).unwrap();
        h.vehicles[cruiser].x = 304.0;
        h.vehicles[cruiser].z = 300.0;
        let t = step(&mut h, 1.0, 3.0);
        assert_eq!(outcome(&h), None, "not yet");
        step(&mut h, t, 2.5);
        assert_eq!(outcome(&h), Some(Outcome2::Arrested));
        assert_eq!(ending(&h), Some(Ending::BoxedIn));
        assert!(h.players["ana"].arrested);
    }

    #[test]
    fn a_cop_on_foot_catches_a_thief_on_foot_and_the_last_catch_ends_it() {
        let mut h = heist();
        let mut now = 1.0;
        for who in ["ana", "ben", "cop"] {
            h.handle(who, false, Msg::Exit, now).unwrap();
        }
        walk(&mut h, "ana", (500.0, 500.0), now);
        walk(&mut h, "ben", (900.0, 900.0), now);
        walk(&mut h, "cop", (501.0, 500.0), now);
        now = step(&mut h, now, 3.2);
        assert!(h.players["ana"].arrested && !h.players["ben"].arrested);
        assert_eq!(outcome(&h), None);
        walk(&mut h, "cop", (700.0, 700.0), now);
        walk(&mut h, "cop", (899.0, 900.0), now + 40.0);
        step(&mut h, now + 40.0, 3.2);
        assert_eq!(outcome(&h), Some(Outcome2::Arrested));
        assert_eq!(ending(&h), Some(Ending::CaughtOnFoot));
    }

    #[test]
    fn the_clock_running_out_is_a_win_for_the_cops() {
        let mut h = heist();
        let ends = match h.phase {
            Phase::Running { ends, .. } => ends,
            _ => panic!(),
        };
        step(&mut h, ends - 0.5, 1.0);
        assert_eq!(outcome(&h), Some(Outcome2::Timeout));
        assert_eq!(ending(&h), Some(Ending::Timeout));
    }

    #[test]
    fn a_strip_crossed_between_two_poses_in_one_tick_still_bites() {
        let mut h = heist();
        let van = h.vehicles.iter().position(|v| v.kind == Kind::Crew).unwrap();
        let (x, z) = (h.vehicles[van].x, h.vehicles[van].z);
        h.spikes.push(Spike {
            id: 99,
            a: (x + 2.0, z - 5.0),
            b: (x + 2.0, z + 5.0),
            until: 100.0,
        });
        for (dx, at) in [(4.0, 1.0), (8.0, 1.05)] {
            let pose = VehiclePose {
                x: x + dx,
                z,
                s: 20.0,
                ..VehiclePose::default()
            };
            h.handle("ana", false, Msg::Vehicle { id: van, pose }, at).unwrap();
        }
        h.tick(1.1, 0.1);
        assert_eq!(h.vehicles[van].damage.tyres, [damage::Tyre::Flat; 4]);
        assert_eq!(h.stats.spikes_hit, 1);
    }

    fn noticed(h: &Heist, to: Audience, start: &str) -> bool {
        h.events
            .iter()
            .any(|e| e.to == to && matches!(&e.what, What::Notice { text } if text.starts_with(start)))
    }

    #[test]
    fn a_car_on_four_rims_is_finished_and_only_an_arrest_while_someone_is_in_it() {
        let mut h = heist();
        let car = parked(&mut h, (300.0, 300.0), Class::Suv, Colour::Black);
        h.vehicles[car].kind = Kind::Stolen;
        h.vehicles[car].damage.tyres = [damage::Tyre::Rim; 4];
        let cruiser = h.vehicles.iter().position(|v| v.kind == Kind::Cruiser).unwrap();
        h.vehicles[cruiser].x = 310.0;
        h.vehicles[cruiser].z = 300.0;
        let t = step(&mut h, 1.0, 5.0);
        assert!(noticed(&h, Audience::Thieves, "This car is finished"));
        assert_eq!(outcome(&h), None, "an empty wreck arrests nobody");
        h.vehicles[car].driver = Some("ben".into());
        step(&mut h, t, 3.5);
        assert_eq!(outcome(&h), Some(Outcome2::Arrested));
        assert_eq!(ending(&h), Some(Ending::Disabled));
    }

    #[test]
    fn a_second_car_replaces_a_finished_one_for_the_police_and_the_buyer() {
        let mut h = heist();
        let first = parked(&mut h, (300.0, 300.0), Class::Suv, Colour::Black);
        h.vehicles[first].kind = Kind::Stolen;
        h.vehicles[first].taken_at = 1.0;
        h.vehicles[first].damage.tyres = [damage::Tyre::Rim; 4];
        h.vehicles[first].damage.break_window();
        h.reported = true;
        let second = parked(&mut h, GATE, Class::Suv, Colour::Navy);
        let take = Take::new(second, "ben", Tier(1));
        h.players.get_mut("ben").unwrap().place = Place::Foot;
        h.car_taken(&take, 50.0);
        assert_eq!(h.target(), Some(second));
        assert!(!h.reported, "nobody has called the second car in yet");
        assert_eq!(h.description().as_deref(), Some("dark SUV"));
        step(&mut h, 50.0, 0.5);
        assert_eq!(outcome(&h), Some(Outcome2::Delivered));
        let Phase::Ended { results } = &h.phase else { panic!() };
        assert_eq!(results.car.as_deref(), Some("dark SUV"));
        assert!(results.condition > 0.9, "paid for the car that arrived");
    }

    fn drive(h: &mut Heist, who: &str, id: usize, dx: f64, s: f64, now: f64) {
        let pose = VehiclePose {
            x: h.vehicles[id].x + dx,
            z: h.vehicles[id].z,
            s,
            lights: true,
            ..VehiclePose::default()
        };
        h.handle(who, false, Msg::Vehicle { id, pose }, now).unwrap();
    }

    #[test]
    fn dispatch_tips_police_off_to_the_contract_towns_and_a_decoy_early_on() {
        let mut h = heist();
        assert_eq!(h.tip(), None);
        step(&mut h, 0.0, tuning::TIP_AFTER + 0.5);
        let tip = h.tip().unwrap();
        assert_eq!(tip.len(), 2 + tuning::TIP_DECOYS);
        assert!(h.contract.as_ref().unwrap().towns.iter().all(|t| tip.contains(t)));
        assert!(noticed(&h, Audience::Cops, "Dispatch: word is a crew"));
        assert!(!noticed(&h, Audience::Thieves, "Dispatch"));
    }

    #[test]
    fn a_crew_car_driven_hot_is_called_in_once_and_not_again_for_a_while() {
        let mut h = heist();
        let van = h.vehicles.iter().position(|v| v.kind == Kind::Crew).unwrap();
        let mut now = 1.0;
        let calls = |h: &Heist| h.pings.iter().filter(|p| p.text.starts_with("Reckless driver")).count();
        for _ in 0..((tuning::RECKLESS_HOLD + 12.0) * 10.0) as usize {
            now += 0.1;
            drive(&mut h, "ana", van, 2.5, 25.0, now);
            h.tick(now, 0.1);
        }
        assert_eq!(calls(&h), 1, "heat {}", h.crew_heat());
        assert!(noticed(&h, Audience::Thieves, "Someone called in your driving"));
        let first = h.pings[0].x;
        for _ in 0..((tuning::RECKLESS_UPDATE + 5.0) * 10.0) as usize {
            now += 0.1;
            drive(&mut h, "ana", van, 2.5, 25.0, now);
            h.tick(now, 0.1);
        }
        assert_eq!(calls(&h), 1, "the one call on the map");
        assert!(h.pings[0].x > first + 200.0, "it follows the car while the driving stays hot");
        let told = |h: &Heist| {
            let reckless = |e: &&Event| matches!(&e.what, What::Notice { text } if text.starts_with("Reckless"));
            h.events.iter().filter(reckless).count()
        };
        assert_eq!(told(&h), 1, "police are told once");
        // Driving at the limit lets the heat fade, and the calls stop.
        for _ in 0..300 {
            now += 0.1;
            drive(&mut h, "ana", van, 1.1, 11.0, now);
            h.tick(now, 0.1);
        }
        let last = h.pings.first().map(|p| p.at);
        for _ in 0..200 {
            now += 0.1;
            drive(&mut h, "ana", van, 1.1, 11.0, now);
            h.tick(now, 0.1);
        }
        assert_eq!(h.pings.first().map(|p| p.at), last, "no fresh sightings of a calm car");
    }

    #[test]
    fn a_crew_driving_at_the_limit_is_never_called_in() {
        let mut h = heist();
        let van = h.vehicles.iter().position(|v| v.kind == Kind::Crew).unwrap();
        let mut now = 1.0;
        for _ in 0..600 {
            now += 0.1;
            drive(&mut h, "ana", van, 1.1, 11.0, now);
            h.tick(now, 0.1);
        }
        assert!(h.pings.is_empty() && h.crew_heat() < 1.0);
    }

    #[test]
    fn a_report_sends_ai_units_to_watch_the_road_back_to_the_port() {
        let mut h = heist();
        let map = h.loader.as_ref().unwrap().map.clone();
        for i in 0..4 {
            let cop = Cop::new(
                format!("ai-{i}"),
                &map.lock().unwrap(),
                (900.0 + i as f64 * 60.0, 900.0),
            );
            h.cops.push(cop);
        }
        h.stolen_from = Some((2000.0, 2000.0));
        h.report(10.0);
        let watching: Vec<P> = h
            .cops
            .iter()
            .filter_map(|c| match c.mode {
                Mode::Watch { x, z, .. } => Some((x, z)),
                _ => None,
            })
            .collect();
        assert_eq!(watching.len(), 2, "half of four units watch");
        for (spot, back) in watching.iter().zip(tuning::APPROACH_AT) {
            let d = dist(*spot, GATE);
            assert!(d > back * 0.5 && d < back * 1.1, "{d} for {back}");
        }
        assert_eq!(
            h.cops.iter().filter(|c| matches!(c.mode, Mode::Respond { .. })).count(),
            2
        );
        assert!(noticed(&h, Audience::Cops, "Dispatch: units are moving to watch"));
    }

    #[test]
    fn a_stuck_crew_car_goes_back_on_the_road_for_clock_and_heat_but_not_near_police() {
        let mut h = heist();
        let van = h.vehicles.iter().position(|v| v.kind == Kind::Crew).unwrap();
        let ends = |h: &Heist| match h.phase {
            Phase::Running { ends, .. } => ends,
            _ => panic!(),
        };
        let before = ends(&h);
        h.vehicles[van].x = 300.0;
        h.vehicles[van].z = 190.0;
        h.vehicles[van].s = 9.0;
        assert_eq!(h.handle("ana", false, Msg::Respawn, 5.0), Err("Stop the car first"));
        assert_eq!(
            h.handle("ben", false, Msg::Respawn, 5.0),
            Err("Only the driver can put the car back on the road")
        );
        h.vehicles[van].s = 0.0;
        let cruiser = h.vehicles.iter().position(|v| v.kind == Kind::Cruiser).unwrap();
        (h.vehicles[cruiser].x, h.vehicles[cruiser].z) = (300.0 + tuning::RESPAWN_CLEAR - 10.0, 190.0);
        assert_eq!(h.handle("ana", false, Msg::Respawn, 5.0), Err("Police are too close"));
        h.vehicles[cruiser].x += 500.0;
        h.handle("ana", false, Msg::Respawn, 5.0).unwrap();
        let v = &h.vehicles[van];
        let on_road = h
            .map()
            .unwrap()
            .nearest_road((v.x, v.z), 50.0)
            .map(|(_, _, d)| d)
            .unwrap();
        assert!(on_road < 4.0, "{on_road} m from a road");
        assert!(
            dist((v.x, v.z), (300.0, 190.0)) < 80.0,
            "the nearest road, not somewhere better"
        );
        assert_eq!(ends(&h), before - tuning::RESPAWN_CLOCK);
        assert_eq!(h.crew_heat(), tuning::RESPAWN_HEAT);
        assert_eq!(
            h.handle("ana", false, Msg::Respawn, 6.0),
            Err("The car was just put back. Give it a moment")
        );
        h.pursuit.update(40.0, Some((0.0, 0.0)), true);
        assert_eq!(
            h.handle("ana", false, Msg::Respawn, 40.0),
            Err("Not while police are after you")
        );
        // A cop gets back on the road freely: there is nobody for them to escape.
        h.handle("cop", false, Msg::Respawn, 41.0).unwrap();
        assert_eq!(ends(&h), before - tuning::RESPAWN_CLOCK);
    }

    #[test]
    fn plate_readers_stand_on_the_numbered_routes_as_the_tiles_name_them() {
        let mut h = heist();
        let road = |z: f64, network: &str, refs: &str| super::super::map::Named {
            a: (0.0, z),
            b: (400.0, z),
            name: String::new(),
            refs: refs.into(),
            network: network.into(),
        };
        h.map().unwrap().named.extend([
            road(5000.0, "us-highway", "1;9"),
            road(9000.0, "us-state", "440"),
            road(13000.0, "road", "CR 508"),
        ]);
        h.find_readers();
        assert_eq!(h.readers, vec![(200.0, 5000.0)]);
    }

    #[test]
    fn two_units_beside_a_chased_car_spin_it_once_and_then_have_to_wait() {
        let mut h = heist();
        let car = parked(&mut h, (600.0, 600.0), Class::Suv, Colour::Black);
        h.vehicles[car].kind = Kind::Stolen;
        h.vehicles[car].driver = Some("ana".into());
        h.vehicles[car].s = 20.0;
        h.reported = true;
        let map = h.loader.as_ref().unwrap().map.clone();
        for side in [-2.2, 2.2] {
            let mut cop = Cop::new("ai".into(), &map.lock().unwrap(), (600.0 + side, 602.5));
            (cop.x, cop.z, cop.h, cop.speed) = (600.0 + side, 602.5, 0.0, 20.0);
            h.cops.push(cop);
        }
        let mut now = 1.0;
        for _ in 0..3 {
            now += 0.1;
            for (c, side) in h.cops.iter_mut().zip([-2.2, 2.2]) {
                (c.x, c.z, c.h, c.speed) = (600.0 + side, 602.5, 0.0, 20.0);
            }
            h.vehicles[car].pose_at = now;
            h.police_tick(now, 0.1);
        }
        assert_eq!(h.stats.spin_outs, 1, "one spin, not one from each side");
        for _ in 0..((tuning::SPIN_EVERY + 0.5) * 10.0) as usize {
            now += 0.1;
            for (c, side) in h.cops.iter_mut().zip([-2.2, 2.2]) {
                (c.x, c.z, c.h, c.speed) = (600.0 + side, 602.5, 0.0, 20.0);
            }
            h.police_tick(now, 0.1);
        }
        assert_eq!(h.stats.spin_outs, 2, "the other unit takes its turn once the car has had time to recover");
    }

    #[test]
    fn teleporting_poses_are_refused() {
        let mut h = heist();
        let van = h.vehicles.iter().position(|v| v.kind == Kind::Crew).unwrap();
        let (x, z) = (h.vehicles[van].x, h.vehicles[van].z);
        h.handle(
            "ana",
            false,
            Msg::Vehicle {
                id: van,
                pose: VehiclePose {
                    x: x + 2000.0,
                    z,
                    h: 0.0,
                    s: 10.0,
                    ..VehiclePose::default()
                },
            },
            1.0,
        )
        .unwrap();
        assert_eq!(h.vehicles[van].x, x);
        h.handle(
            "ben",
            false,
            Msg::Vehicle {
                id: van,
                pose: VehiclePose {
                    x: x + 3.0,
                    z,
                    ..VehiclePose::default()
                },
            },
            1.0,
        )
        .unwrap();
        assert_eq!(h.vehicles[van].x, x, "riders do not drive");
    }
}
