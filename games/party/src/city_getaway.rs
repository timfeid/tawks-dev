//! The getaway driver, a host option. The van stops being a parked spot in
//! a garage and becomes a second vehicle on the patrol car's driving model:
//! a robber takes the wheel, the carrier meets it at the kerb, and a patrol
//! car can ram it. Everything here is gated on the option, so a night
//! without it plays exactly as before.
use super::*;

/// A loaded van is slower than a patrol car, so a chase can be won.
pub const VAN_TOP_SPEED: f32 = 12.5;
/// How close a robber stands to take the wheel.
pub const BOARD_RANGE: f32 = 4.;
/// A bag only goes in while the van is slower than this.
pub const LOAD_SPEED: f32 = 2.;
/// How far the carrier may be from the van while loading it.
pub const LOAD_RANGE: f32 = 3.5;
/// A vehicle's footprint is three circles of this radius along its length.
const BODY: f32 = 1.;
/// How far the end circles sit from the middle of a patrol car, and of the
/// longer van.
const PATROL_REACH: f32 = 0.9;
const VAN_REACH: f32 = 1.3;
/// A touch at or above this speed is a crash; below it they only stop.
pub const CRASH_SPEED: f32 = 5.;
/// How long the driver of the slower vehicle is dazed by a crash.
pub const CRASH_DAZE: f32 = 1.2;
const CRASH_GUARD: f32 = 2.5;
const CRASH_SHUNT: f32 = 1.5;

#[derive(Clone, Copy, Debug)]
pub(super) struct Van {
    pub at: (f32, f32),
    pub yaw: f32,
    pub speed: f32,
    pub driver: Option<u8>,
    /// Seconds of flat tyre left.
    pub tire: f32,
    /// No second crash until this runs out.
    guard: f32,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct VanView {
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    pub driver: Option<u8>,
    pub speed: f32,
    pub flat: bool,
}

/// What a touch between two vehicles comes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Contact {
    /// Too slow to hurt: both stop.
    Bump,
    /// The patrol car was the faster: the van takes the damage.
    VanLoses,
    /// The van was the faster: the patrol car takes the damage.
    PatrolLoses,
}

/// The faster vehicle wins a crash. Level speeds go to the patrol car,
/// which is the heavier.
pub fn contact(patrol_speed: f32, van_speed: f32) -> Contact {
    let (patrol, van) = (patrol_speed.abs(), van_speed.abs());
    if patrol.max(van) < CRASH_SPEED {
        Contact::Bump
    } else if patrol >= van {
        Contact::VanLoses
    } else {
        Contact::PatrolLoses
    }
}

fn footprint(at: (f32, f32), yaw: f32, reach: f32) -> [(f32, f32); 3] {
    let along = (yaw.sin() * reach, yaw.cos() * reach);
    [
        at,
        (at.0 + along.0, at.1 + along.1),
        (at.0 - along.0, at.1 - along.1),
    ]
}

/// Whether a patrol car and the van overlap, each standing where and
/// facing as given.
pub fn touching(patrol: ((f32, f32), f32), van: ((f32, f32), f32)) -> bool {
    let van = footprint(van.0, van.1, VAN_REACH);
    footprint(patrol.0, patrol.1, PATROL_REACH)
        .iter()
        .any(|p| van.iter().any(|v| distance(*p, *v) < BODY * 2.))
}

impl CityGame {
    pub fn getaway(&self) -> bool {
        self.getaway.is_some()
    }
    /// Parks the van at the kerb outside the job's garage and makes it
    /// drivable. Called once when the option is on.
    pub(super) fn park_getaway_van(&mut self) {
        let garage = self.map.garages[self.van % self.map.garages.len()].van;
        let (at, yaw) = self
            .map
            .clear_lanes(garage, 0.)
            .into_iter()
            .min_by(|a, b| distance(a.0, garage).total_cmp(&distance(b.0, garage)))
            .unwrap_or((self.map.road_point(garage), 0.));
        self.getaway = Some(Van {
            at,
            yaw,
            speed: 0.,
            driver: None,
            tire: 0.,
            guard: 0.,
        });
    }
    /// Turns the option on in a running night, for tests and scripted
    /// reviews.
    #[cfg(any(test, feature = "qa"))]
    pub fn qa_getaway(&mut self, at: Option<((f32, f32), f32)>) {
        self.config.getaway = true;
        self.park_getaway_van();
        if let (Some(van), Some((at, yaw))) = (self.getaway.as_mut(), at) {
            van.at = at;
            van.yaw = yaw;
        }
    }
    /// Where a robber on foot would sit down at the wheel, if they may.
    pub(super) fn van_to_board(&self, a: &Actor) -> Option<((f32, f32), f32)> {
        let van = self.getaway?;
        (a.side == Side::Crew
            && van.driver.is_none()
            && !self.carrying(a.seat)
            && distance(a.at, van.at) < BOARD_RANGE)
            .then_some((van.at, van.yaw))
    }
    pub(super) fn take_the_wheel(&mut self, seat: u8) {
        if let Some(van) = self.getaway.as_mut() {
            van.driver = Some(seat);
        }
    }
    /// The driver gets out, or is thrown out: the van stays where it is.
    pub(super) fn leave_the_wheel(&mut self, index: usize) {
        let a = &mut self.actors[index];
        let (seat, at, yaw) = (a.seat, a.car_at, a.car_yaw);
        a.tire = 0.;
        if let Some(van) = self.getaway.as_mut().filter(|van| van.driver == Some(seat)) {
            van.driver = None;
            van.at = at;
            van.yaw = yaw;
            van.speed = 0.;
        }
    }
    /// Whether a bag may go in the van right now.
    pub(super) fn van_takes_bags(&self) -> bool {
        self.getaway.is_none_or(|van| van.speed.abs() <= LOAD_SPEED)
    }
    pub(super) fn van_view(&self, me: Option<&Actor>) -> Option<VanView> {
        let van = self.getaway?;
        me.is_none_or(|me| me.side == Side::Crew || self.views(me, van.at))
            .then_some(VanView {
                x: van.at.0,
                z: van.at.1,
                yaw: van.yaw,
                driver: van.driver,
                speed: van.speed,
                flat: van.tire > 0.,
            })
    }
    /// The van's footprint, so traffic waits behind it as it does behind
    /// a patrol car.
    pub(super) fn van_obstacles(&self) -> Vec<(f32, f32)> {
        self.getaway.map_or_else(Vec::new, |van| {
            footprint(van.at, van.yaw, VAN_REACH).to_vec()
        })
    }
    /// The bot who drives: the first spare robber, unless a player is at
    /// the van to take it.
    pub(super) fn bot_driver(&self) -> Option<u8> {
        let van = self.getaway?;
        let player_wants_it = van.speed.abs() < 1.
            && self.actors.iter().any(|a| {
                a.side == Side::Crew
                    && !a.automated
                    && !a.jailed
                    && !self.carrying(a.seat)
                    && distance(a.at, van.at) < BOARD_RANGE + 2.
            });
        if player_wants_it {
            return None;
        }
        if let Some(driver) = van.driver {
            return self
                .actors
                .iter()
                .find(|a| a.seat == driver && a.automated)
                .map(|a| a.seat);
        }
        self.actors
            .iter()
            .filter(|a| {
                a.side == Side::Crew
                    && a.automated
                    && a.dummy.is_none()
                    && !a.jailed
                    && !self.carrying(a.seat)
                    && self.role(a.seat).is_none()
                    && self.crew_post(a.seat) == hud::Post::Lure
            })
            .map(|a| a.seat)
            .min()
    }
    /// Where the bot driver is headed: to the van on foot, then to the
    /// kerb nearest the bag, stopping short so the carrier can load.
    pub(super) fn driver_goal(&self, a: &Actor) -> Option<((f32, f32), bool)> {
        let van = self.getaway?;
        if self.bot_driver() != Some(a.seat) {
            return None;
        }
        if !a.in_car {
            return Some((van.at, false));
        }
        let bag = self
            .actors
            .iter()
            .filter(|c| self.carrying(c.seat))
            .map(|c| c.at)
            .chain(self.loose_bags())
            .min_by(|x, y| distance(*x, a.at).total_cmp(&distance(*y, a.at)));
        Some(match bag {
            Some(bag) if distance(a.at, bag) > 6. => (self.map.road_point(bag), false),
            _ => (a.at, false),
        })
    }
    /// Bot drivers get in when they reach the van, and get out for a
    /// player who walks up to a stopped one.
    pub(super) fn bot_driver_changes(&mut self) {
        let Some(van) = self.getaway else { return };
        let wanted = self.bot_driver();
        let changes: Vec<u8> = self
            .actors
            .iter()
            .filter(|a| a.side == Side::Crew && a.automated && !a.jailed && a.stun <= 0.)
            .filter(|a| {
                if a.in_car {
                    wanted != Some(a.seat) && van.speed.abs() < 1.
                } else {
                    wanted == Some(a.seat) && self.van_to_board(a).is_some()
                }
            })
            .map(|a| a.seat)
            .collect();
        for seat in changes {
            self.toggle_car(seat);
        }
    }
    /// Runs after everyone has moved: follows the driver, settles any
    /// touch between the van and a patrol car, and stops a load the van
    /// has driven away from.
    pub(super) fn tick_getaway(&mut self, dt: f32) {
        let Some(mut van) = self.getaway else { return };
        van.guard = (van.guard - dt).max(0.);
        let driver = van
            .driver
            .and_then(|seat| self.actors.iter().position(|a| a.seat == seat && a.in_car));
        match driver {
            Some(d) => {
                let a = &self.actors[d];
                van.at = a.at;
                van.yaw = a.car_yaw;
                van.speed = a.drive_speed;
                van.tire = a.tire;
            }
            None => {
                van.driver = None;
                van.speed = 0.;
                van.tire = (van.tire - dt).max(0.);
            }
        }
        self.getaway = Some(van);
        let touching = self
            .actors
            .iter()
            .enumerate()
            .filter(|(_, p)| p.side == Side::Police)
            .map(|(index, p)| (index, if p.in_car { p.drive_speed } else { 0. }))
            .find(|(index, _)| {
                let p = &self.actors[*index];
                touching((p.car_at, p.car_yaw), (van.at, van.yaw))
            });
        if let Some((patrol, patrol_speed)) = touching {
            self.settle_contact(patrol, patrol_speed, driver);
        }
        let van = self.getaway.unwrap_or(van);
        let stranded: Vec<usize> = self
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                a.check
                    .as_ref()
                    .is_some_and(|check| check.kind == CheckKind::Pressure)
                    && (van.speed.abs() > LOAD_SPEED || distance(a.at, van.at) > LOAD_RANGE)
            })
            .map(|(index, _)| index)
            .collect();
        for index in stranded {
            let a = &mut self.actors[index];
            a.check = None;
            a.check_wait = 0.5;
            a.notice = Some(("The van pulled away.", NOTICE_SECONDS));
        }
    }
    fn settle_contact(&mut self, patrol: usize, patrol_speed: f32, driver: Option<usize>) {
        let Some(mut van) = self.getaway else { return };
        let cop = self.actors[patrol].clone();
        let away = {
            let gap = (van.at.0 - cop.car_at.0, van.at.1 - cop.car_at.1);
            let len = gap.0.hypot(gap.1);
            if len > 0.01 {
                (gap.0 / len, gap.1 / len)
            } else {
                (cop.car_yaw.sin(), cop.car_yaw.cos())
            }
        };
        let outcome = if van.guard > 0. {
            Contact::Bump
        } else {
            contact(patrol_speed, van.speed)
        };
        let middle = (
            (van.at.0 + cop.car_at.0) / 2.,
            (van.at.1 + cop.car_at.1) / 2.,
        );
        match outcome {
            Contact::Bump => {
                // Whoever is moving backs off the other; nobody is hurt.
                let map = &self.map;
                let clear = |sign: f32, van_moves: bool| {
                    (1..=30)
                        .map(|step| step as f32 * 0.15 * sign)
                        .find_map(|by| {
                            let shift = |at: (f32, f32)| (at.0 + away.0 * by, at.1 + away.1 * by);
                            let (car, body) = if van_moves {
                                (cop.car_at, shift(van.at))
                            } else {
                                (shift(cop.car_at), van.at)
                            };
                            let moved = if van_moves { body } else { car };
                            (map.drivable(moved) && !touching((car, cop.car_yaw), (body, van.yaw)))
                                .then_some(moved)
                        })
                };
                if van.speed.abs() >= patrol_speed.abs() {
                    if let Some(d) = driver {
                        let spot = clear(1., true);
                        let a = &mut self.actors[d];
                        if let Some(spot) = spot {
                            a.at = spot;
                            a.car_at = spot;
                        }
                        a.drive_speed = 0.;
                        van.at = a.at;
                        van.speed = 0.;
                    }
                } else if cop.in_car {
                    let spot = clear(-1., false);
                    let p = &mut self.actors[patrol];
                    if let Some(spot) = spot {
                        p.at = spot;
                        p.car_at = spot;
                    }
                    p.drive_speed = 0.;
                }
            }
            Contact::VanLoses => {
                van.guard = CRASH_GUARD;
                van.tire = items::FLAT_SECONDS;
                let shunted = (
                    van.at.0 + away.0 * CRASH_SHUNT,
                    van.at.1 + away.1 * CRASH_SHUNT,
                );
                if self.map.drivable(shunted) {
                    van.at = shunted;
                }
                van.speed = 0.;
                self.actors[patrol].drive_speed *= 0.3;
                self.deeds(cop.seat).rams += 1;
                let victim = driver.map(|d| self.actors[d].seat);
                self.impact_on("crash", middle, victim, patrol_speed.abs());
                if let Some(d) = driver {
                    let a = &mut self.actors[d];
                    a.car_at = van.at;
                    a.at = van.at;
                    a.drive_speed = 0.;
                    self.getaway = Some(van);
                    self.throw_from_van(d);
                    let a = &mut self.actors[d];
                    a.stun = a.stun.max(CRASH_DAZE);
                    a.notice = Some(("Rammed. The van has a flat.", NOTICE_SECONDS));
                    van = self.getaway.unwrap_or(van);
                }
            }
            Contact::PatrolLoses => {
                van.guard = CRASH_GUARD;
                let force = van.speed.abs();
                van.speed *= 0.3;
                if let Some(d) = driver {
                    self.actors[d].drive_speed *= 0.3;
                    let seat = self.actors[d].seat;
                    self.deeds(seat).rams += 1;
                }
                let shunted = (
                    cop.car_at.0 - away.0 * CRASH_SHUNT,
                    cop.car_at.1 - away.1 * CRASH_SHUNT,
                );
                let shunt_ok = self.map.drivable(shunted);
                let p = &mut self.actors[patrol];
                p.tire = items::FLAT_SECONDS;
                p.repair = 0.;
                if shunt_ok {
                    p.car_at = shunted;
                    if p.in_car {
                        p.at = shunted;
                    }
                }
                if p.in_car {
                    p.drive_speed = 0.;
                    p.stun = p.stun.max(CRASH_DAZE);
                    p.notice = Some(("Rammed. Your car has a flat.", NOTICE_SECONDS));
                }
                let victim = cop.in_car.then_some(cop.seat);
                self.impact_on("crash", middle, victim, force);
            }
        }
        self.getaway = Some(van);
    }
    /// Puts the driver on the road beside the van.
    fn throw_from_van(&mut self, index: usize) {
        self.leave_the_wheel(index);
        let map = &self.map;
        let a = &mut self.actors[index];
        a.in_car = false;
        a.path.clear();
        a.drive_speed = 0.;
        a.interact = false;
        if let Some(at) = [(2.8, 0.), (-2.8, 0.), (0., 2.8), (0., -2.8)]
            .into_iter()
            .map(|(dx, dz)| (a.at.0 + dx, a.at.1 + dz))
            .find(|p| map.walkable(*p))
        {
            a.at = at;
        }
    }
}
