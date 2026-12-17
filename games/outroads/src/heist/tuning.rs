//! The numbers Port Run is balanced with, in one place: how long a run is
//! for how far the contract sends the crew, what gives police something to
//! answer before a car is stolen, how spikes and crashes wear a car down,
//! and what getting back on the road costs.

/// Average speeds measured over played runs, meters per second: driving out
/// at the limit, and coming back as fast as the roads allow.
pub const LEGAL_PACE: f64 = 19.0;
pub const HOT_PACE: f64 = 26.0;
/// Seconds allowed for finding the car on foot and taking it.
pub const WORK_SECS: f64 = 180.0;
/// Slack on top of the drive out, the work and the drive back.
pub const CLOCK_MARGIN: f64 = 1.1;
/// Towns in each length, nearest first by road: the nearest few are short, the next medium, the rest long.
pub const TOWNS_PER_LENGTH: usize = 3;
/// How far past the towns and the port the road network is loaded for routes and police, meters.
pub const ROADS_PAD: f64 = 1500.0;

/// Seconds into a run before dispatch tells police which towns to expect a crew in.
pub const TIP_AFTER: f64 = 30.0;
/// Towns named in the tip that are not in the contract.
pub const TIP_DECOYS: usize = 1;
/// Heat a crew car must hold, and for how long, before someone calls its driving in.
pub const RECKLESS_HEAT: f64 = 70.0;
pub const RECKLESS_HOLD: f64 = 8.0;
/// Seconds before a car that calmed down can be called in afresh, and how far off a caller's position is.
pub const RECKLESS_EVERY: f64 = 60.0;
pub const RECKLESS_FUZZ: f64 = 150.0;
/// While the driving stays hot, a fresh sighting this often, sending units this many seconds of driving ahead of the car.
pub const RECKLESS_UPDATE: f64 = 15.0;
pub const RECKLESS_LEAD: f64 = 10.0;
/// AI units sent to a reckless driver call. The rest is left to police players.
pub const RECKLESS_UNITS: usize = 1;
/// After a theft is reported, AI units watch the way back to the port at
/// these distances from the gate along the road, and for this long.
pub const APPROACH_AT: [f64; 2] = [900.0, 2200.0];
pub const APPROACH_WATCH: f64 = 900.0;
/// A watching unit sees this far, all round, since it sits facing traffic.
pub const WATCH_SIGHT: f64 = 110.0;

/// Seconds a chased car has between spin-outs from any unit, and before the same unit may try again.
pub const SPIN_EVERY: f64 = 10.0;
pub const SPIN_EVERY_UNIT: f64 = 20.0;

/// Seconds of driving before a flat front tyre is down to the rim, and a rear one.
pub const FRONT_RIM_AFTER: f64 = 25.0;
pub const REAR_RIM_AFTER: f64 = 70.0;
/// Hits slower than this do nothing, meters per second.
pub const DAMAGE_FROM: f64 = 5.0;
/// Hits at least this hard reach the engine even through a front end that is already gone.
pub const HARD_HIT: f64 = 20.0;
pub const HARD_HIT_ENGINE: f64 = 0.2;

/// Getting a stuck car back on the road: what it costs, how long before it
/// can be done again, and how clear of police the crew has to be.
pub const RESPAWN_CLOCK: f64 = 20.0;
pub const RESPAWN_HEAT: f64 = 15.0;
pub const RESPAWN_EVERY: f64 = 30.0;
pub const RESPAWN_CLEAR: f64 = 250.0;
/// The car has to be all but stopped, and a road has to be this close.
pub const RESPAWN_STOPPED: f64 = 2.0;
pub const RESPAWN_REACH: f64 = 300.0;
