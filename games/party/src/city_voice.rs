//! Proximity voice, as rules: how loudly each player hears each other
//! player during a night, and who gives themselves away by talking. The
//! server works this out because only it knows every position and wall; a
//! listener is sent a gain and a pan for each seated player and nothing else.
use super::*;

/// Teammates always hear each other at least this loudly, by radio.
pub const RADIO_FLOOR: f32 = 0.6;
/// Inside this distance a voice is at full volume.
pub const VOICE_FULL: f32 = 4.;
/// Beyond this distance the other side is silent.
pub const VOICE_RANGE: f32 = 20.;
/// A wall between two players scales the proximity part of the gain.
pub const WALL_FACTOR: f32 = 0.5;
/// The other side sees a ripple on a talking player this close, through walls.
pub const HUSH_RADIUS: f32 = 20.;
/// Gains are sent in this many steps, so they cannot be read as a range finder.
pub const GAIN_STEPS: f32 = 16.;
/// Pans are sent in this many steps from centre to either side.
pub const PAN_STEPS: f32 = 4.;
/// How much of the way a sent gain moves toward its target on each update.
pub const SMOOTHING: f32 = 0.35;
/// A player who has not been reported speaking for this long is silent.
pub const SPEAKING_SECONDS: f32 = 1.5;

/// One speaker in a listener's mix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceGain {
    pub seat: u8,
    pub gain: f32,
    pub pan: f32,
}

/// How loud a voice is by distance alone: full inside `VOICE_FULL`, a smooth
/// fall to exactly nothing at `VOICE_RANGE`, and quieter through a wall.
pub fn proximity(distance: f32, wall: bool) -> f32 {
    if !distance.is_finite() || distance >= VOICE_RANGE {
        return 0.;
    }
    let t = ((distance - VOICE_FULL) / (VOICE_RANGE - VOICE_FULL)).clamp(0., 1.);
    let fall = 1. - t * t * (3. - 2. * t);
    fall * if wall { WALL_FACTOR } else { 1. }
}

/// Rounds a gain to one of the sent steps; silence stays exactly zero.
pub fn quantise(gain: f32) -> f32 {
    if !gain.is_finite() || gain <= 0. {
        return 0.;
    }
    ((gain.clamp(0., 1.) * GAIN_STEPS).round() / GAIN_STEPS).max(1. / GAIN_STEPS)
}

pub fn quantise_pan(pan: f32) -> f32 {
    if !pan.is_finite() {
        return 0.;
    }
    (pan.clamp(-1., 1.) * PAN_STEPS).round() / PAN_STEPS
}

/// Smooths one listener's gains between updates and quantises what is sent.
#[derive(Clone, Debug, Default)]
pub struct VoiceMixer {
    held: Vec<(u8, f32)>,
}

impl VoiceMixer {
    /// The gains to send for these targets; seats no longer present are dropped.
    pub fn update(&mut self, targets: &[VoiceGain]) -> Vec<VoiceGain> {
        self.held
            .retain(|(seat, _)| targets.iter().any(|t| t.seat == *seat));
        targets
            .iter()
            .map(|target| {
                let gain = match self.held.iter_mut().find(|h| h.0 == target.seat) {
                    Some(held) => {
                        held.1 += (target.gain - held.1) * SMOOTHING;
                        // Close enough is there: silence must reach exactly zero.
                        if (held.1 - target.gain).abs() < 0.5 / GAIN_STEPS {
                            held.1 = target.gain;
                        }
                        held.1
                    }
                    None => {
                        self.held.push((target.seat, target.gain));
                        target.gain
                    }
                };
                VoiceGain {
                    seat: target.seat,
                    gain: quantise(gain),
                    pan: quantise_pan(target.pan),
                }
            })
            .collect()
    }
    pub fn clear(&mut self) {
        self.held.clear();
    }
}

impl CityGame {
    /// Proximity voice applies only while a night is being played: never in
    /// the briefing, the countdown, the sandbox or once the night is settled.
    pub fn voice_active(&self) -> bool {
        self.config.proximity_voice
            && (!self.sandbox || self.staged_voice)
            && !self.briefing()
            && self.time >= 3.
            && self.resolved.is_none()
    }
    /// What `listener` should hear of every other seat, before smoothing.
    /// None when the rule is not in force or the listener is not playing.
    pub fn voice_mix(&self, listener: u8) -> Option<Vec<VoiceGain>> {
        if !self.voice_active() {
            return None;
        }
        let me = self.actors.iter().find(|a| a.seat == listener)?;
        Some(
            self.actors
                .iter()
                .filter(|a| a.seat != listener)
                .map(|speaker| {
                    let d = distance(me.at, speaker.at);
                    let wall = self.map.sight_blocked(me.at, speaker.at);
                    let near = proximity(d, wall);
                    let same = speaker.side == me.side;
                    let gain = if same { near.max(RADIO_FLOOR) } else { near };
                    // Direction is only given for someone the listener can
                    // already see, and a radio voice has none.
                    let placed = near > 0. && (same || self.views_actor(me, speaker));
                    let pan = if placed && d > 0.5 {
                        let (dx, dz) = (speaker.at.0 - me.at.0, speaker.at.1 - me.at.1);
                        (dx * me.yaw.cos() - dz * me.yaw.sin()) / d
                    } else {
                        0.
                    };
                    VoiceGain {
                        seat: speaker.seat,
                        gain,
                        pan,
                    }
                })
                .collect(),
        )
    }
    /// The player's app reports whether they are talking.
    pub fn set_speaking(&mut self, seat: u8, speaking: bool) {
        let until = if speaking {
            self.time + SPEAKING_SECONDS
        } else {
            0.
        };
        if let Some(a) = self.actors.iter_mut().find(|a| a.seat == seat) {
            a.speaking_until = until;
        }
    }
    pub(super) fn speaking(&self, a: &Actor) -> bool {
        self.voice_active() && a.speaking_until > self.time && (!a.automated || self.staged_voice)
    }
    /// Turns the rule on in a sandbox with this seat talking, for scripted reviews.
    #[cfg(any(test, feature = "qa"))]
    pub fn qa_talking(&mut self, seat: u8) {
        self.config.proximity_voice = true;
        self.staged_voice = true;
        self.set_speaking(seat, true);
    }
    /// Hush: whether `me` is shown that `other` is talking. Teammates always;
    /// the other side within the ripple's reach, walls or not.
    pub(super) fn hears_ripple(&self, me: &Actor, other: &Actor) -> bool {
        self.speaking(other) && (other.side == me.side || distance(me.at, other.at) <= HUSH_RADIUS)
    }
}

#[cfg(test)]
#[path = "city_voice_tests.rs"]
mod tests;
