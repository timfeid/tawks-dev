//! Native Web-parity Sound Kit preset library & 48 kHz synthesizer matching
//! `apps/tawks/src/lib/cosmetics/categories/sound-kit/presets.ts` and
//! `apps/tawks/src/lib/intro/synth.ts`.
//!
//! Renders each preset once into a cached 48 kHz mono `f32` buffer and plays it
//! through `crate::sounds::play_pcm_samples` so notification and ringtone previews
//! sound identical to Web/Tauri.

use crate::sounds::{self, SoundName, MIX_RATE};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum SoundKind {
    Notify,
    Ringtone,
}

#[derive(Copy, Clone, Debug)]
enum VoiceKind {
    Glass,
    Wood,
    Chip,
    Bell,
    Pluck,
    Pop,
    Horn,
    Pick,
    Sub,
}

#[derive(Copy, Clone, Debug)]
struct NoteEvent {
    step: u32,
    pitch: u8,
    len_steps: u32,
    voice: VoiceKind,
    track_gain: f32,
    vol: u8,
}

#[derive(Copy, Clone, Debug)]
struct DrumEvent {
    step: u32,
    is_hat: bool,
    vol: u8,
}

pub struct SoundPreset {
    pub id: &'static str,
    pub kind: SoundKind,
    pub name: &'static str,
    pub blurb: &'static str,
    bpm: f32,
    steps: u32,
    notes: &'static [NoteEvent],
    drums: &'static [DrumEvent],
}

const LEAD_LVL: f32 = 0.42;
const SECOND_LVL: f32 = 0.30;
const BASS_LVL: f32 = 0.50;

pub const NOTIFY_PRESETS: &[SoundPreset] = &[
    SoundPreset {
        id: "glassy",
        kind: SoundKind::Notify,
        name: "Glassy",
        blurb: "Two taps on a thin glass, rising.",
        bpm: 180.0,
        steps: 4,
        notes: &[
            NoteEvent { step: 0, pitch: 79, len_steps: 1, voice: VoiceKind::Glass, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 1, pitch: 84, len_steps: 3, voice: VoiceKind::Glass, track_gain: LEAD_LVL, vol: 85 },
        ],
        drums: &[],
    },
    SoundPreset {
        id: "woody",
        kind: SoundKind::Notify,
        name: "Woody",
        blurb: "A knock on a wooden bar and a lower answer.",
        bpm: 160.0,
        steps: 4,
        notes: &[
            NoteEvent { step: 0, pitch: 74, len_steps: 1, voice: VoiceKind::Wood, track_gain: LEAD_LVL, vol: 90 },
            NoteEvent { step: 1, pitch: 69, len_steps: 3, voice: VoiceKind::Wood, track_gain: LEAD_LVL, vol: 90 },
        ],
        drums: &[],
    },
    SoundPreset {
        id: "chip",
        kind: SoundKind::Notify,
        name: "Chip",
        blurb: "A quick game-console blip up the scale.",
        bpm: 200.0,
        steps: 4,
        notes: &[
            NoteEvent { step: 0, pitch: 72, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 62 },
            NoteEvent { step: 1, pitch: 79, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 62 },
            NoteEvent { step: 2, pitch: 84, len_steps: 2, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 62 },
        ],
        drums: &[],
    },
    SoundPreset {
        id: "bell",
        kind: SoundKind::Notify,
        name: "Bell",
        blurb: "One soft bell with a fourth under it.",
        bpm: 120.0,
        steps: 4,
        notes: &[
            NoteEvent { step: 0, pitch: 71, len_steps: 4, voice: VoiceKind::Bell, track_gain: SECOND_LVL, vol: 85 },
            NoteEvent { step: 0, pitch: 76, len_steps: 4, voice: VoiceKind::Bell, track_gain: SECOND_LVL, vol: 85 },
        ],
        drums: &[],
    },
    SoundPreset {
        id: "pluck",
        kind: SoundKind::Notify,
        name: "Pluck",
        blurb: "Three plucked notes, light and quick.",
        bpm: 180.0,
        steps: 4,
        notes: &[
            NoteEvent { step: 0, pitch: 67, len_steps: 1, voice: VoiceKind::Pluck, track_gain: SECOND_LVL, vol: 85 },
            NoteEvent { step: 1, pitch: 74, len_steps: 1, voice: VoiceKind::Pluck, track_gain: SECOND_LVL, vol: 85 },
            NoteEvent { step: 2, pitch: 79, len_steps: 2, voice: VoiceKind::Pluck, track_gain: SECOND_LVL, vol: 85 },
        ],
        drums: &[],
    },
    SoundPreset {
        id: "pop",
        kind: SoundKind::Notify,
        name: "Soft pop",
        blurb: "Two little round pops.",
        bpm: 200.0,
        steps: 4,
        notes: &[
            NoteEvent { step: 0, pitch: 72, len_steps: 1, voice: VoiceKind::Pop, track_gain: LEAD_LVL, vol: 90 },
            NoteEvent { step: 2, pitch: 79, len_steps: 2, voice: VoiceKind::Pop, track_gain: LEAD_LVL, vol: 90 },
        ],
        drums: &[],
    },
    SoundPreset {
        id: "rise",
        kind: SoundKind::Notify,
        name: "Two-note rise",
        blurb: "A warm horn going up a fifth.",
        bpm: 150.0,
        steps: 4,
        notes: &[
            NoteEvent { step: 0, pitch: 67, len_steps: 2, voice: VoiceKind::Horn, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 2, pitch: 74, len_steps: 2, voice: VoiceKind::Horn, track_gain: LEAD_LVL, vol: 85 },
        ],
        drums: &[],
    },
    SoundPreset {
        id: "thud",
        kind: SoundKind::Notify,
        name: "Muted thud",
        blurb: "A low, damped knock you feel more than hear.",
        bpm: 120.0,
        steps: 4,
        notes: &[NoteEvent {
            step: 0,
            pitch: 36,
            len_steps: 2,
            voice: VoiceKind::Pick,
            track_gain: BASS_LVL,
            vol: 95,
        }],
        drums: &[DrumEvent { step: 0, is_hat: false, vol: 70 }],
    },
];

pub const RINGTONE_PRESETS: &[SoundPreset] = &[
    SoundPreset {
        id: "steps",
        kind: SoundKind::Ringtone,
        name: "Wooden steps",
        blurb: "Wooden bars climbing twice, then a pause.",
        bpm: 120.0,
        steps: 24,
        notes: &[
            NoteEvent { step: 0, pitch: 67, len_steps: 1, voice: VoiceKind::Wood, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 1, pitch: 71, len_steps: 1, voice: VoiceKind::Wood, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 2, pitch: 74, len_steps: 1, voice: VoiceKind::Wood, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 4, pitch: 79, len_steps: 2, voice: VoiceKind::Wood, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 8, pitch: 67, len_steps: 1, voice: VoiceKind::Wood, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 9, pitch: 71, len_steps: 1, voice: VoiceKind::Wood, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 10, pitch: 74, len_steps: 1, voice: VoiceKind::Wood, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 12, pitch: 76, len_steps: 2, voice: VoiceKind::Wood, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 4, pitch: 55, len_steps: 2, voice: VoiceKind::Wood, track_gain: SECOND_LVL, vol: 60 },
            NoteEvent { step: 12, pitch: 57, len_steps: 2, voice: VoiceKind::Wood, track_gain: SECOND_LVL, vol: 60 },
        ],
        drums: &[],
    },
    SoundPreset {
        id: "pocket",
        kind: SoundKind::Ringtone,
        name: "Pocket chip",
        blurb: "Two short chip trills with room between them.",
        bpm: 160.0,
        steps: 32,
        notes: &[
            NoteEvent { step: 0, pitch: 79, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 1, pitch: 76, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 2, pitch: 79, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 3, pitch: 76, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 4, pitch: 79, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 5, pitch: 76, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 6, pitch: 79, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 7, pitch: 76, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 16, pitch: 79, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 17, pitch: 76, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 18, pitch: 79, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 19, pitch: 76, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 20, pitch: 79, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 21, pitch: 76, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 22, pitch: 79, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
            NoteEvent { step: 23, pitch: 76, len_steps: 1, voice: VoiceKind::Chip, track_gain: LEAD_LVL, vol: 55 },
        ],
        drums: &[],
    },
    SoundPreset {
        id: "twotone",
        kind: SoundKind::Ringtone,
        name: "Two-tone bell",
        blurb: "A bell going back and forth between two notes.",
        bpm: 120.0,
        steps: 24,
        notes: &[
            NoteEvent { step: 0, pitch: 76, len_steps: 2, voice: VoiceKind::Bell, track_gain: SECOND_LVL, vol: 85 },
            NoteEvent { step: 2, pitch: 72, len_steps: 2, voice: VoiceKind::Bell, track_gain: SECOND_LVL, vol: 85 },
            NoteEvent { step: 4, pitch: 76, len_steps: 2, voice: VoiceKind::Bell, track_gain: SECOND_LVL, vol: 85 },
            NoteEvent { step: 6, pitch: 72, len_steps: 2, voice: VoiceKind::Bell, track_gain: SECOND_LVL, vol: 85 },
        ],
        drums: &[],
    },
    SoundPreset {
        id: "groove",
        kind: SoundKind::Ringtone,
        name: "Pluck groove",
        blurb: "A plucked line over a soft beat, round and round.",
        bpm: 120.0,
        steps: 28,
        notes: &[
            NoteEvent { step: 0, pitch: 64, len_steps: 1, voice: VoiceKind::Pluck, track_gain: SECOND_LVL, vol: 80 },
            NoteEvent { step: 3, pitch: 67, len_steps: 1, voice: VoiceKind::Pluck, track_gain: SECOND_LVL, vol: 80 },
            NoteEvent { step: 6, pitch: 71, len_steps: 1, voice: VoiceKind::Pluck, track_gain: SECOND_LVL, vol: 80 },
            NoteEvent { step: 8, pitch: 69, len_steps: 2, voice: VoiceKind::Pluck, track_gain: SECOND_LVL, vol: 80 },
            NoteEvent { step: 12, pitch: 64, len_steps: 1, voice: VoiceKind::Pluck, track_gain: SECOND_LVL, vol: 80 },
            NoteEvent { step: 15, pitch: 67, len_steps: 1, voice: VoiceKind::Pluck, track_gain: SECOND_LVL, vol: 80 },
            NoteEvent { step: 18, pitch: 72, len_steps: 2, voice: VoiceKind::Pluck, track_gain: SECOND_LVL, vol: 80 },
            NoteEvent { step: 0, pitch: 40, len_steps: 6, voice: VoiceKind::Sub, track_gain: BASS_LVL, vol: 70 },
            NoteEvent { step: 12, pitch: 45, len_steps: 6, voice: VoiceKind::Sub, track_gain: BASS_LVL, vol: 70 },
        ],
        drums: &[
            DrumEvent { step: 0, is_hat: false, vol: 55 },
            DrumEvent { step: 12, is_hat: false, vol: 55 },
            DrumEvent { step: 0, is_hat: true, vol: 55 },
            DrumEvent { step: 4, is_hat: true, vol: 55 },
            DrumEvent { step: 8, is_hat: true, vol: 55 },
            DrumEvent { step: 12, is_hat: true, vol: 55 },
            DrumEvent { step: 16, is_hat: true, vol: 55 },
            DrumEvent { step: 20, is_hat: true, vol: 55 },
        ],
    },
    SoundPreset {
        id: "chime",
        kind: SoundKind::Ringtone,
        name: "Glass chime",
        blurb: "Four glass notes rising, left to ring.",
        bpm: 100.0,
        steps: 20,
        notes: &[
            NoteEvent { step: 0, pitch: 72, len_steps: 2, voice: VoiceKind::Glass, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 2, pitch: 76, len_steps: 2, voice: VoiceKind::Glass, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 4, pitch: 79, len_steps: 2, voice: VoiceKind::Glass, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 6, pitch: 84, len_steps: 6, voice: VoiceKind::Glass, track_gain: LEAD_LVL, vol: 85 },
            NoteEvent { step: 6, pitch: 67, len_steps: 6, voice: VoiceKind::Glass, track_gain: SECOND_LVL, vol: 55 },
        ],
        drums: &[],
    },
];

pub fn presets_for(kind: SoundKind) -> &'static [SoundPreset] {
    match kind {
        SoundKind::Notify => NOTIFY_PRESETS,
        SoundKind::Ringtone => RINGTONE_PRESETS,
    }
}

pub fn find_preset(id_or_name: &str) -> Option<&'static SoundPreset> {
    NOTIFY_PRESETS
        .iter()
        .chain(RINGTONE_PRESETS.iter())
        .find(|p| p.id.eq_ignore_ascii_case(id_or_name) || p.name.eq_ignore_ascii_case(id_or_name))
}

fn midi_hz(pitch: u8) -> f32 {
    440.0 * 2.0_f32.powf((pitch as f32 - 69.0) / 12.0)
}

fn loudness(vol: u8) -> f32 {
    (vol as f32 / 100.0).powf(1.6)
}

fn struck_env(dt: f32, peak: f32, decay: f32, attack: f32) -> f32 {
    if dt < 0.0 {
        return 0.0;
    }
    if dt < attack {
        peak * (dt / attack.max(1e-5))
    } else {
        peak * (-(dt - attack) / (decay * 0.25).max(1e-4)).exp()
    }
}

fn shaped_env(dt: f32, hold: f32, peak: f32, attack: f32, sustain: f32, release: f32) -> f32 {
    if dt < 0.0 {
        return 0.0;
    }
    let hold = hold.max(attack + 0.01);
    if dt < attack {
        peak * (dt / attack.max(1e-5))
    } else if dt < hold {
        let target = peak * sustain;
        target + (peak - target) * (-(dt - attack) / 0.09).exp()
    } else if dt < hold + release {
        let t = (dt - hold) / release.max(1e-5);
        peak * sustain * (1.0 - t).max(0.0)
    } else {
        0.0
    }
}

fn saw(phase: f32) -> f32 {
    2.0 * (phase - (phase + 0.5).floor())
}

fn square(phase: f32) -> f32 {
    if phase.fract() < 0.5 { 1.0 } else { -1.0 }
}

fn triangle(phase: f32) -> f32 {
    let f = phase.fract();
    if f < 0.25 {
        4.0 * f
    } else if f < 0.75 {
        2.0 - 4.0 * f
    } else {
        4.0 * f - 4.0
    }
}

struct Rng(u32);
impl Rng {
    fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        let u = (t ^ (t >> 14)) as f32 / 4_294_967_296.0;
        u * 2.0 - 1.0
    }
}

struct OnePoleLp {
    y: f32,
}
impl OnePoleLp {
    fn new() -> Self {
        Self { y: 0.0 }
    }
    fn step(&mut self, x: f32, cutoff_hz: f32, sr: f32) -> f32 {
        let a = (2.0 * PI * cutoff_hz / (2.0 * PI * cutoff_hz + sr)).clamp(0.001, 0.999);
        self.y += a * (x - self.y);
        self.y
    }
}

struct OnePoleHp {
    y: f32,
    prev_x: f32,
}
impl OnePoleHp {
    fn new() -> Self {
        Self { y: 0.0, prev_x: 0.0 }
    }
    fn step(&mut self, x: f32, cutoff_hz: f32, sr: f32) -> f32 {
        let rc = 1.0 / (2.0 * PI * cutoff_hz.max(10.0));
        let dt = 1.0 / sr;
        let a = rc / (rc + dt);
        let out = a * (self.y + x - self.prev_x);
        self.prev_x = x;
        self.y = out;
        out
    }
}

/// 2-pole Chamberlin/Andrew Simper State-Variable Filter for rich analog resonance & warmth.
struct Svf {
    ic1eq: f32,
    ic2eq: f32,
}
impl Svf {
    fn new() -> Self {
        Self { ic1eq: 0.0, ic2eq: 0.0 }
    }
    #[inline]
    fn step_lp(&mut self, x: f32, cutoff_hz: f32, q: f32, sr: f32) -> f32 {
        let fc = cutoff_hz.clamp(25.0, sr * 0.42);
        let g = (PI * fc / sr).tan();
        let k = 1.0 / q.clamp(0.5, 8.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;
        v2
    }
    #[inline]
    fn step_bp(&mut self, x: f32, cutoff_hz: f32, q: f32, sr: f32) -> f32 {
        let fc = cutoff_hz.clamp(25.0, sr * 0.42);
        let g = (PI * fc / sr).tan();
        let k = 1.0 / q.clamp(0.5, 10.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;
        v1
    }
}

/// Studio mastering bus: warm low-shelf body (+2.8 dB @ 165 Hz), gentle stereo early reflections,
/// soft analog tape saturation, anti-click fades, and clean peak normalization (`-1.2 dBFS`).
fn master_stereo_bus(dry: &[(f32, f32)], room_wet: f32, target_peak: f32) -> Vec<(f32, f32)> {
    let n = dry.len();
    if n == 0 {
        return Vec::new();
    }
    let sr = MIX_RATE as f32;
    let mut wet = dry.to_vec();

    // 1. Asymmetric L/R studio early reflections (tight spatial width without muddiness)
    if room_wet > 0.001 {
        let taps_l: [(f32, f32); 3] = [(11.5, 0.16), (23.0, 0.11), (41.0, 0.06)];
        let taps_r: [(f32, f32); 3] = [(15.0, 0.16), (29.5, 0.11), (47.0, 0.06)];
        let mut lp_l = OnePoleLp::new();
        let mut lp_r = OnePoleLp::new();
        let mut refl = vec![(0.0f32, 0.0f32); n];
        for &(ms, g) in &taps_l {
            let d = ((ms * 0.001) * sr) as usize;
            let k = g * room_wet;
            for i in d..n {
                refl[i].0 += (dry[i - d].0 * 0.72 + dry[i - d].1 * 0.28) * k;
            }
        }
        for &(ms, g) in &taps_r {
            let d = ((ms * 0.001) * sr) as usize;
            let k = g * room_wet;
            for i in d..n {
                refl[i].1 += (dry[i - d].1 * 0.72 + dry[i - d].0 * 0.28) * k;
            }
        }
        for i in 0..n {
            wet[i].0 += lp_l.step(refl[i].0, 4200.0, sr);
            wet[i].1 += lp_r.step(refl[i].1, 4200.0, sr);
        }
    }

    // 2. Warm low-shelf body boost (+2.8 dB below ~185 Hz) + DC blocker (22 Hz HPF)
    let mut low_l = OnePoleLp::new();
    let mut low_r = OnePoleLp::new();
    let mut dc_l = OnePoleHp::new();
    let mut dc_r = OnePoleHp::new();
    let mut raw_peak = 0.0001f32;
    for s in &mut wet {
        let bl = low_l.step(s.0, 185.0, sr);
        let br = low_r.step(s.1, 185.0, sr);
        s.0 = dc_l.step(s.0 + bl * 0.36, 22.0, sr);
        s.1 = dc_r.step(s.1 + br * 0.36, 22.0, sr);
        raw_peak = raw_peak.max(s.0.abs()).max(s.1.abs());
    }

    // 3. Punchy analog soft-drive + consistent peak normalization + anti-click fades
    let drive_in = (0.95 / raw_peak).clamp(0.65, 2.8);
    let ceil_norm = 1.45_f32.tanh();
    let fade_in = (0.0025 * sr) as usize;
    let fade_out = (0.045 * sr).min(n as f32 * 0.25) as usize;

    let mut post_peak = 0.0001f32;
    for (i, s) in wet.iter_mut().enumerate() {
        let mut env = 1.0f32;
        if i < fade_in && fade_in > 0 {
            env *= i as f32 / fade_in as f32;
        }
        if i + fade_out > n && fade_out > 0 {
            env *= (n - i) as f32 / fade_out as f32;
        }
        s.0 = ((s.0 * drive_in * 1.45).tanh() / ceil_norm) * env;
        s.1 = ((s.1 * drive_in * 1.45).tanh() / ceil_norm) * env;
        post_peak = post_peak.max(s.0.abs()).max(s.1.abs());
    }

    let norm = (target_peak / post_peak).min(1.6);
    for s in &mut wet {
        s.0 = (s.0 * norm).clamp(-0.96, 0.96);
        s.1 = (s.1 * norm).clamp(-0.96, 0.96);
    }
    wet
}

#[inline]
fn add_stereo(buf: &mut [(f32, f32)], idx: usize, l: f32, r: f32) {
    if idx < buf.len() {
        buf[idx].0 += l;
        buf[idx].1 += r;
    }
}

/// Add a punchy stereo voice note (`pan`: `-1.0..1.0`) with warm sub-body & tactile transient.
fn render_voice_stereo(buf: &mut [(f32, f32)], ev: &NoteEvent, at_sec: f32, dur_sec: f32, pan: f32) {
    let sr = MIX_RATE as f32;
    let f = midi_hz(ev.pitch);
    let gain = ev.track_gain * loudness(ev.vol);
    let start_idx = (at_sec * sr).round() as usize;
    if start_idx >= buf.len() {
        return;
    }
    let pan_l = ((1.0 - pan.clamp(-1.0, 1.0)) * 0.5).sqrt();
    let pan_r = ((1.0 + pan.clamp(-1.0, 1.0)) * 0.5).sqrt();

    let tail_sec = match ev.voice {
        VoiceKind::Glass => 1.25,
        VoiceKind::Bell => 1.45,
        VoiceKind::Wood | VoiceKind::Pluck | VoiceKind::Pick => 0.56,
        VoiceKind::Pop => 0.24,
        VoiceKind::Horn => dur_sec + 0.28,
        VoiceKind::Chip => dur_sec + 0.08,
        VoiceKind::Sub => dur_sec + 0.14,
    };
    let n_samples = ((tail_sec * sr).ceil() as usize).min(buf.len() - start_idx);
    let mut rng = Rng(0x1357_9bdf ^ ((ev.pitch as u32) << 8) ^ ev.step);

    match ev.voice {
        VoiceKind::Glass => {
            // Crystalline glass marimba with ±4ct stereo spread + warm octave-down body + 2ms mallet snap
            let partials: [(f32, f32, f32); 4] = [
                (1.0, 0.62, 0.95),
                (2.0, 0.26, 0.55),
                (3.01, 0.14, 0.34),
                (5.40, 0.06, 0.18),
            ];
            let det = 2.0_f32.powf(4.0 / 1200.0);
            let mut bp = Svf::new();
            for i in 0..n_samples {
                let dt = i as f32 / sr;
                let outer = struck_env(dt, 0.65, 0.95, 0.0018);
                let mut sl = 0.0;
                let mut sr_v = 0.0;
                for &(ratio, pg, pdec) in &partials {
                    let pf = f * ratio;
                    if pf <= 12_500.0 {
                        let e = struck_env(dt, pg, pdec, 0.0018);
                        sl += (2.0 * PI * pf * dt).sin() * e;
                        sr_v += (2.0 * PI * pf * det * dt).sin() * e;
                    }
                }
                // Warm octave-down body for fullness + crisp mallet transient
                let sub = (2.0 * PI * (f * 0.5) * dt).sin() * struck_env(dt, 0.34, 0.24, 0.0015);
                let tap = if dt < 0.015 {
                    bp.step_bp(rng.next_f32(), (f * 2.5).clamp(1200.0, 5200.0), 2.2, sr)
                        * struck_env(dt, 0.28, 0.006, 0.0004)
                } else {
                    0.0
                };
                let l = (sl * outer + sub + tap) * gain * 1.45 * pan_l;
                let r = (sr_v * outer + sub + tap) * gain * 1.45 * pan_r;
                add_stereo(buf, start_idx + i, l, r);
            }
        }
        VoiceKind::Wood => {
            // Punchy rosewood marimba bar: fundamental + woody 3.93x overtone + warm sub + resonant mallet thock
            let mut bp = Svf::new();
            let mut phase_sub = 0.0f32;
            for i in 0..n_samples {
                let dt = i as f32 / sr;
                let outer = struck_env(dt, 0.80, 0.34, 0.0012);
                let fund_l = (2.0 * PI * f * dt).sin();
                let fund_r = (2.0 * PI * f * 1.0022 * dt).sin();
                let ov = (2.0 * PI * f * 3.93 * dt).sin() * struck_env(dt, 0.24, 0.045, 0.001);
                let sub_f = if dt < 0.022 {
                    (f * 0.5) * (1.0 + 0.35 * (1.0 - dt / 0.022))
                } else {
                    f * 0.5
                };
                phase_sub += sub_f / sr;
                let sub = (2.0 * PI * phase_sub).sin() * struck_env(dt, 0.42, 0.16, 0.001);
                let knock = if dt < 0.025 {
                    bp.step_bp(rng.next_f32(), (f * 3.2).clamp(800.0, 4600.0), 1.8, sr)
                        * struck_env(dt, 0.45, 0.009, 0.0004)
                } else {
                    0.0
                };
                let l = ((fund_l + ov + knock) * outer + sub) * gain * 1.45 * pan_l;
                let r = ((fund_r + ov + knock) * outer + sub) * gain * 1.45 * pan_r;
                add_stereo(buf, start_idx + i, l, r);
            }
        }
        VoiceKind::Bell => {
            // Lush Rhodes/bell FM chime with stereo detuned carriers + warm low fundamental
            let mut pc_l = 0.0f32;
            let mut pc_r = 0.0f32;
            let mut pm = 0.0f32;
            let det = 2.0_f32.powf(5.0 / 1200.0);
            for i in 0..n_samples {
                let dt = i as f32 / sr;
                let idx_hz = f * (0.15 + 2.4 * (-dt / 0.14).exp());
                let mod_sig = (2.0 * PI * pm).sin() * idx_hz;
                pm += (f * 3.0) / sr;
                pc_l += (f + mod_sig) / sr;
                pc_r += (f * det + mod_sig) / sr;
                let body = (2.0 * PI * (f * 0.5) * dt).sin() * struck_env(dt, 0.32, 0.38, 0.002);
                let amp = struck_env(dt, 0.68, 1.20, 0.0018);
                let l = ((2.0 * PI * pc_l).sin() * amp + body) * gain * 1.50 * pan_l;
                let r = ((2.0 * PI * pc_r).sin() * amp + body) * gain * 1.50 * pan_r;
                add_stereo(buf, start_idx + i, l, r);
            }
        }
        VoiceKind::Chip => {
            // Fat dual-detuned retro pulse unison + warm sub-triangle foundation
            let mut svf_l = Svf::new();
            let mut svf_r = Svf::new();
            let det = 2.0_f32.powf(7.0 / 1200.0);
            for i in 0..n_samples {
                let dt = i as f32 / sr;
                let cutoff = 1800.0 + 4800.0 * (-dt / 0.07).exp();
                let sl = 0.48 * square(f * dt) + 0.16 * square(f * 2.0 * dt);
                let sr_v = 0.48 * square(f * det * dt) + 0.16 * square(f * 2.0 * det * dt);
                let sub = 0.34 * triangle(f * 0.5 * dt);
                let fl = svf_l.step_lp(sl, cutoff, 1.1, sr) + sub;
                let fr = svf_r.step_lp(sr_v, cutoff, 1.1, sr) + sub;
                let amp = shaped_env(dt, dur_sec, 0.72, 0.002, 0.78, 0.045);
                add_stereo(buf, start_idx + i, fl * amp * gain * 1.4 * pan_l, fr * amp * gain * 1.4 * pan_r);
            }
        }
        VoiceKind::Pluck => {
            // Resonant SVF stereo analog pluck with crisp filter bite + warm sub anchor
            let mut svf_l = Svf::new();
            let mut svf_r = Svf::new();
            let f_hi = (f * 10.0).min(7200.0);
            let f_lo = (f * 1.35).max(280.0);
            let det = 2.0_f32.powf(6.0 / 1200.0);
            for i in 0..n_samples {
                let dt = i as f32 / sr;
                let cutoff = f_lo + (f_hi - f_lo) * (-dt / 0.055).exp();
                let sl = 0.52 * saw(f * dt) + 0.28 * square(f * 1.003 * dt);
                let sr_v = 0.52 * saw(f * det * dt) + 0.28 * square(f * 0.997 * dt);
                let sub = (2.0 * PI * (f * 0.5) * dt).sin() * struck_env(dt, 0.30, 0.20, 0.0015);
                let fl = svf_l.step_lp(sl, cutoff, 1.6, sr);
                let fr = svf_r.step_lp(sr_v, cutoff, 1.6, sr);
                let amp = struck_env(dt, 0.78, 0.42, 0.0015);
                add_stereo(
                    buf,
                    start_idx + i,
                    (fl * amp + sub) * gain * 1.50 * pan_l,
                    (fr * amp + sub) * gain * 1.50 * pan_r,
                );
            }
        }
        VoiceKind::Pop => {
            // Punchy tactile acoustic pop with crisp pitch-drop + low-mid body
            let mut phase = 0.0f32;
            let mut phase_sub = 0.0f32;
            for i in 0..n_samples {
                let dt = i as f32 / sr;
                let cur_f = if dt < 0.032 {
                    f * 2.35 * (1.0 / 2.35_f32).powf(dt / 0.032)
                } else {
                    f
                };
                phase += cur_f / sr;
                phase_sub += (cur_f * 0.5) / sr;
                let amp = struck_env(dt, 0.88, 0.13, 0.0015);
                let body = (2.0 * PI * phase).sin() * 0.78 + (2.0 * PI * phase_sub).sin() * 0.38;
                let s = body * amp * gain * 1.45;
                add_stereo(buf, start_idx + i, s * pan_l, s * pan_r);
            }
        }
        VoiceKind::Horn => {
            // Warm Prophet-style stereo brass pad through opening resonant SVF + sub warmth
            let mut svf_l = Svf::new();
            let mut svf_r = Svf::new();
            let det = 2.0_f32.powf(7.0 / 1200.0);
            let f_hi = (f * 3.8).min(2800.0);
            for i in 0..n_samples {
                let dt = i as f32 / sr;
                let cutoff = if dt < 0.075 {
                    320.0 * (f_hi / 320.0).powf(dt / 0.075)
                } else {
                    f_hi
                };
                let sl = 0.56 * triangle(f * dt) + 0.38 * saw(f * det * dt) + 0.24 * (2.0 * PI * f * 0.5 * dt).sin();
                let sr_v = 0.56 * triangle(f * (1.0 / det) * dt) + 0.38 * saw(f * dt) + 0.24 * (2.0 * PI * f * 0.5 * dt).sin();
                let fl = svf_l.step_lp(sl, cutoff, 1.25, sr);
                let fr = svf_r.step_lp(sr_v, cutoff, 1.25, sr);
                let amp = shaped_env(dt, dur_sec, 1.0, 0.035, 0.90, 0.18);
                add_stereo(buf, start_idx + i, fl * amp * gain * 1.38 * pan_l, fr * amp * gain * 1.38 * pan_r);
            }
        }
        VoiceKind::Pick => {
            // Deep punchy damped bass pluck with crisp attack transient
            let mut svf = Svf::new();
            for i in 0..n_samples {
                let dt = i as f32 / sr;
                let cutoff = 320.0 + (2200.0 - 320.0) * (-dt / 0.065).exp();
                let sig = 0.45 * square(f * dt) + 0.65 * (2.0 * PI * f * dt).sin();
                let filt = svf.step_lp(sig, cutoff, 1.4, sr);
                let amp = struck_env(dt, 0.92, 0.44, 0.0012);
                let s = filt * amp * gain * 1.45;
                add_stereo(buf, start_idx + i, s * pan_l, s * pan_r);
            }
        }
        VoiceKind::Sub => {
            // Deep chesty 808-style sub with fast 28ms punch drop + harmonic warmth
            let mut phase = 0.0f32;
            let norm = 2.0_f32.tanh();
            for i in 0..n_samples {
                let dt = i as f32 / sr;
                let cur_f = if dt < 0.028 {
                    f * 1.65 * (1.0 / 1.65_f32).powf(dt / 0.028)
                } else {
                    f
                };
                phase += cur_f / sr;
                let raw = 0.92 * (2.0 * PI * phase).sin() + 0.28 * triangle(f * 2.0 * dt);
                let warm = (raw * 2.0).tanh() / norm;
                let amp = shaped_env(dt, dur_sec, 0.95, 0.004, 0.88, 0.08);
                let s = warm * amp * gain * 1.15;
                add_stereo(buf, start_idx + i, s * pan_l, s * pan_r);
            }
        }
    }
}

fn render_drum_stereo(buf: &mut [(f32, f32)], ev: &DrumEvent, at_sec: f32) {
    let sr = MIX_RATE as f32;
    let start_idx = (at_sec * sr).round() as usize;
    if start_idx >= buf.len() {
        return;
    }
    let gain = 0.90 * loudness(ev.vol);
    let mut rng = Rng(0x2468_ace1 ^ ev.step);

    if ev.is_hat {
        let mut hp = OnePoleHp::new();
        let n_samples = ((0.08 * sr) as usize).min(buf.len() - start_idx);
        for i in 0..n_samples {
            let dt = i as f32 / sr;
            let s = hp.step(rng.next_f32(), 8200.0, sr) * struck_env(dt, 0.30, 0.032, 0.0008) * gain;
            add_stereo(buf, start_idx + i, s * 0.92, s * 1.08);
        }
    } else {
        // Punchy studio kick: 155Hz -> 48Hz pitch punch + chesty saturation + crisp beater click
        let mut bp = Svf::new();
        let mut phase = 0.0f32;
        let n_samples = ((0.28 * sr) as usize).min(buf.len() - start_idx);
        for i in 0..n_samples {
            let dt = i as f32 / sr;
            let f = if dt < 0.055 {
                155.0 * (48.0 / 155.0_f32).powf(dt / 0.055)
            } else {
                48.0
            };
            phase += f / sr;
            let body = ((2.0 * PI * phase).sin() * 1.35).tanh() * struck_env(dt, 1.0, 0.20, 0.0008);
            let click = if dt < 0.018 {
                bp.step_bp(rng.next_f32(), 2400.0, 1.5, sr) * struck_env(dt, 0.42, 0.008, 0.0004)
            } else {
                0.0
            };
            let s = (body + click) * gain;
            add_stereo(buf, start_idx + i, s, s);
        }
    }
}

/// Add a crisp mechanical/tactile transient snap (1.5–8ms) for unmistakable button & toggle feel.
fn render_tactile_click(buf: &mut [(f32, f32)], at_sec: f32, center_hz: f32, gain: f32, pan: f32) {
    let sr = MIX_RATE as f32;
    let start_idx = (at_sec * sr).round() as usize;
    if start_idx >= buf.len() {
        return;
    }
    let n_samples = ((0.022 * sr) as usize).min(buf.len() - start_idx);
    let mut bp = Svf::new();
    let mut rng = Rng(0x55aa_1234 ^ (center_hz as u32));
    let pan_l = ((1.0 - pan) * 0.5).sqrt();
    let pan_r = ((1.0 + pan) * 0.5).sqrt();
    let mut phase = 0.0f32;
    for i in 0..n_samples {
        let dt = i as f32 / sr;
        let f_drop = center_hz * (0.45 + 0.55 * (-dt / 0.005).exp());
        phase += f_drop / sr;
        let ping = (2.0 * PI * phase).sin() * struck_env(dt, 0.65, 0.012, 0.0003);
        let snap = bp.step_bp(rng.next_f32(), center_hz * 1.4, 2.2, sr)
            * struck_env(dt, 0.55, 0.006, 0.0002);
        let s = (ping + snap) * gain;
        add_stereo(buf, start_idx + i, s * pan_l, s * pan_r);
    }
}

/// Add a resonant sweeping synth chord tone (ideal for ANC Deafen/Undeafen & Stream power cues).
fn render_sweep_tone(
    buf: &mut [(f32, f32)],
    at_sec: f32,
    dur_sec: f32,
    pitch: u8,
    cut_start: f32,
    cut_end: f32,
    gain: f32,
    pan: f32,
) {
    let sr = MIX_RATE as f32;
    let start_idx = (at_sec * sr).round() as usize;
    if start_idx >= buf.len() {
        return;
    }
    let f = midi_hz(pitch);
    let det = 2.0_f32.powf(5.5 / 1200.0);
    let n_samples = (((dur_sec + 0.16) * sr).ceil() as usize).min(buf.len() - start_idx);
    let mut svf_l = Svf::new();
    let mut svf_r = Svf::new();
    let pan_l = ((1.0 - pan) * 0.5).sqrt();
    let pan_r = ((1.0 + pan) * 0.5).sqrt();
    for i in 0..n_samples {
        let dt = i as f32 / sr;
        let frac = (dt / dur_sec.max(0.02)).clamp(0.0, 1.0);
        let cutoff = cut_start * (cut_end / cut_start.max(20.0)).powf(frac);
        let sl = 0.50 * saw(f * dt) + 0.45 * (2.0 * PI * f * dt).sin() + 0.30 * (2.0 * PI * f * 0.5 * dt).sin();
        let sr_v = 0.50 * saw(f * det * dt) + 0.45 * (2.0 * PI * f * det * dt).sin() + 0.30 * (2.0 * PI * f * 0.5 * dt).sin();
        let fl = svf_l.step_lp(sl, cutoff, 1.55, sr);
        let fr = svf_r.step_lp(sr_v, cutoff, 1.55, sr);
        let env = shaped_env(dt, dur_sec, 0.85, 0.008, 0.78, 0.14);
        add_stereo(buf, start_idx + i, fl * env * gain * pan_l, fr * env * gain * pan_r);
    }
}

/// Synthesize a Sound Kit preset into a cached 48 kHz stereo `(L, R)` studio master.
pub fn render_preset_stereo(preset: &SoundPreset) -> Arc<Vec<(f32, f32)>> {
    static CACHE: OnceLock<Mutex<HashMap<&'static str, Arc<Vec<(f32, f32)>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(hit) = g.get(preset.id) {
            return hit.clone();
        }
    }

    let step_sec = 60.0 / preset.bpm / 4.0;
    let tail_sec = match preset.kind {
        SoundKind::Notify => 0.48,
        SoundKind::Ringtone => 0.58,
    };
    let max_sec = match preset.kind {
        SoundKind::Notify => 1.35,
        SoundKind::Ringtone => 4.0,
    };
    let total_sec = (preset.steps as f32 * step_sec + tail_sec).min(max_sec);
    let total_samples = ((total_sec * MIX_RATE as f32).ceil() as usize).max(1);
    let mut mix = vec![(0.0f32, 0.0f32); total_samples];

    for (idx, ev) in preset.notes.iter().enumerate() {
        // Gentle alternating stereo spread across notes while keeping bass centered
        let pan = if ev.pitch < 52 {
            0.0
        } else if idx % 2 == 0 {
            -0.18
        } else {
            0.18
        };
        render_voice_stereo(
            &mut mix,
            ev,
            ev.step as f32 * step_sec,
            ev.len_steps as f32 * step_sec,
            pan,
        );
    }
    for d in preset.drums {
        render_drum_stereo(&mut mix, d, d.step as f32 * step_sec);
    }

    let mastered = master_stereo_bus(&mix, 1.0, 0.86);
    let arc = Arc::new(mastered);
    if let Ok(mut g) = cache.lock() {
        g.insert(preset.id, arc.clone());
    }
    arc
}

/// Mono downmix of `render_preset_stereo` (used by Settings waveform strips & unit tests).
pub fn render_preset_pcm(preset: &SoundPreset) -> Arc<Vec<f32>> {
    static CACHE: OnceLock<Mutex<HashMap<&'static str, Arc<Vec<f32>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(hit) = g.get(preset.id) {
            return hit.clone();
        }
    }
    let stereo = render_preset_stereo(preset);
    let mono: Vec<f32> = stereo.iter().map(|&(l, r)| (l + r) * 0.5).collect();
    let arc = Arc::new(mono);
    if let Ok(mut g) = cache.lock() {
        g.insert(preset.id, arc.clone());
    }
    arc
}

fn current_month_day() -> (u32, u32) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (month, day)
}

/// Render our bespoke, punchy, full-bodied 48 kHz stereo studio sound for every `SoundName`.
/// Honors any custom Sound Kit preset chosen by the user in Settings -> Notifications!
pub fn render_app_sound_stereo(name: SoundName) -> Arc<Vec<(f32, f32)>> {
    // Respect custom Sound Kit selections in Settings -> Notifications when user changed them
    if !cfg!(test) {
        let custom_slot = match name {
            SoundName::Message => Some(("messages", "glassy")),
            SoundName::Invite => Some(("invites", "rise")),
            SoundName::Ring => Some(("calls", "steps")),
            _ => None,
        };
        if let Some((slot, default_id)) = custom_slot {
            let chosen = selected_preset_id(slot, default_id);
            if chosen != default_id {
                if let Some(p) = find_preset(&chosen) {
                    return render_preset_stereo(p);
                }
            }
        }
    }

    static APP_CACHE: OnceLock<Mutex<HashMap<SoundName, Arc<Vec<(f32, f32)>>>>> = OnceLock::new();
    let cache = APP_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(hit) = g.get(&name) {
            return hit.clone();
        }
    }

    let sr = MIX_RATE as f32;
    let mk_buf = |secs: f32| vec![(0.0f32, 0.0f32); (secs * sr).ceil() as usize];
    let note = |pitch: u8, voice: VoiceKind, track_gain: f32, vol: u8| NoteEvent {
        step: 0,
        pitch,
        len_steps: 1,
        voice,
        track_gain,
        vol,
    };

    let (mix, room_wet, peak) = match name {
        SoundName::Message => {
            // Crisp, warm double-tap marimba-glass rising a 4th (G5 -> C6) over tight sub body
            let mut b = mk_buf(0.56);
            render_tactile_click(&mut b, 0.0, 2200.0, 0.22, -0.15);
            render_voice_stereo(&mut b, &note(79, VoiceKind::Wood, 0.50, 92), 0.0, 0.14, -0.20);
            render_voice_stereo(&mut b, &note(79, VoiceKind::Glass, 0.42, 86), 0.0, 0.18, 0.16);
            render_voice_stereo(&mut b, &note(55, VoiceKind::Sub, 0.34, 72), 0.0, 0.09, 0.0);

            render_tactile_click(&mut b, 0.088, 2800.0, 0.20, 0.18);
            render_voice_stereo(&mut b, &note(84, VoiceKind::Glass, 0.56, 94), 0.088, 0.34, 0.22);
            render_voice_stereo(&mut b, &note(72, VoiceKind::Wood, 0.36, 82), 0.088, 0.22, -0.18);
            render_voice_stereo(&mut b, &note(60, VoiceKind::Sub, 0.36, 76), 0.088, 0.14, 0.0);
            (b, 0.95, 0.84)
        }
        SoundName::Mute => {
            // Tactile mechanical switch thock + damped descending fifth (E4 -> A3)
            let mut b = mk_buf(0.32);
            render_tactile_click(&mut b, 0.0, 1900.0, 0.42, 0.0);
            render_voice_stereo(&mut b, &note(64, VoiceKind::Wood, 0.50, 88), 0.0, 0.08, -0.15);
            render_tactile_click(&mut b, 0.068, 1200.0, 0.38, 0.0);
            render_voice_stereo(&mut b, &note(57, VoiceKind::Pop, 0.58, 92), 0.068, 0.14, 0.15);
            render_voice_stereo(&mut b, &note(45, VoiceKind::Sub, 0.48, 86), 0.068, 0.11, 0.0);
            (b, 0.45, 0.84)
        }
        SoundName::Unmute => {
            // Crisp mechanical snap + bright open rising fifth (A3 -> E4 + A4 sparkle)
            let mut b = mk_buf(0.36);
            render_tactile_click(&mut b, 0.0, 1700.0, 0.38, -0.12);
            render_voice_stereo(&mut b, &note(57, VoiceKind::Pop, 0.52, 88), 0.0, 0.09, -0.15);
            render_voice_stereo(&mut b, &note(45, VoiceKind::Sub, 0.40, 78), 0.0, 0.08, 0.0);
            render_tactile_click(&mut b, 0.065, 2900.0, 0.34, 0.15);
            render_voice_stereo(&mut b, &note(64, VoiceKind::Wood, 0.56, 94), 0.065, 0.18, 0.18);
            render_voice_stereo(&mut b, &note(69, VoiceKind::Glass, 0.38, 84), 0.072, 0.22, -0.22);
            (b, 0.65, 0.85)
        }
        SoundName::Deafen => {
            // Weighted ANC-style lowpass seal drop (D4 -> A3 -> D3 + deep chesty sub)
            let mut b = mk_buf(0.46);
            render_tactile_click(&mut b, 0.0, 1400.0, 0.35, 0.0);
            render_sweep_tone(&mut b, 0.0, 0.11, 62, 2600.0, 420.0, 0.52, -0.18);
            render_sweep_tone(&mut b, 0.09, 0.18, 57, 1600.0, 260.0, 0.58, 0.18);
            render_voice_stereo(&mut b, &note(38, VoiceKind::Sub, 0.68, 94), 0.08, 0.22, 0.0);
            render_drum_stereo(&mut b, &DrumEvent { step: 0, is_hat: false, vol: 68 }, 0.09);
            (b, 0.55, 0.86)
        }
        SoundName::Undeafen => {
            // Bright opening bloom (A3 -> D4 -> F#4 -> A4) with opening resonant filter
            let mut b = mk_buf(0.50);
            render_tactile_click(&mut b, 0.0, 2200.0, 0.30, 0.0);
            render_sweep_tone(&mut b, 0.0, 0.14, 57, 450.0, 3200.0, 0.44, -0.20);
            render_sweep_tone(&mut b, 0.07, 0.20, 62, 700.0, 4600.0, 0.50, 0.20);
            render_voice_stereo(&mut b, &note(66, VoiceKind::Glass, 0.42, 86), 0.12, 0.26, -0.24);
            render_voice_stereo(&mut b, &note(69, VoiceKind::Bell, 0.46, 88), 0.14, 0.30, 0.24);
            render_voice_stereo(&mut b, &note(50, VoiceKind::Sub, 0.42, 78), 0.07, 0.16, 0.0);
            (b, 0.85, 0.86)
        }
        SoundName::PttPress => {
            // Ultra-snappy radio key-up click + warm A4 micro-tone
            let mut b = mk_buf(0.11);
            render_tactile_click(&mut b, 0.0, 3000.0, 0.55, 0.0);
            render_voice_stereo(&mut b, &note(69, VoiceKind::Pop, 0.48, 86), 0.004, 0.055, 0.12);
            render_voice_stereo(&mut b, &note(57, VoiceKind::Sub, 0.36, 76), 0.004, 0.045, 0.0);
            (b, 0.20, 0.82)
        }
        SoundName::PttRelease => {
            // Ultra-snappy radio release tick + damped E4 drop
            let mut b = mk_buf(0.10);
            render_tactile_click(&mut b, 0.0, 1800.0, 0.50, 0.0);
            render_voice_stereo(&mut b, &note(64, VoiceKind::Pop, 0.44, 82), 0.004, 0.050, -0.12);
            (b, 0.20, 0.78)
        }
        SoundName::Join => {
            // Confident, warm rising major-9th studio chord (C4 -> E4 -> G4 -> B4 -> D5 + deep C3 punch)
            let mut b = mk_buf(0.76);
            render_drum_stereo(&mut b, &DrumEvent { step: 0, is_hat: false, vol: 66 }, 0.0);
            render_voice_stereo(&mut b, &note(48, VoiceKind::Sub, 0.56, 88), 0.0, 0.30, 0.0);
            render_voice_stereo(&mut b, &note(60, VoiceKind::Wood, 0.46, 88), 0.0, 0.22, -0.24);
            render_voice_stereo(&mut b, &note(64, VoiceKind::Pluck, 0.44, 86), 0.065, 0.24, 0.22);
            render_voice_stereo(&mut b, &note(67, VoiceKind::Bell, 0.48, 90), 0.130, 0.32, -0.18);
            render_voice_stereo(&mut b, &note(71, VoiceKind::Glass, 0.40, 86), 0.195, 0.36, 0.26);
            render_voice_stereo(&mut b, &note(74, VoiceKind::Glass, 0.44, 88), 0.230, 0.40, -0.12);
            (b, 1.05, 0.88)
        }
        SoundName::Leave => {
            // Gentle, full 2-note descending cue (G4 -> D4 over warm G3)
            let mut b = mk_buf(0.46);
            render_voice_stereo(&mut b, &note(67, VoiceKind::Wood, 0.48, 86), 0.0, 0.14, 0.18);
            render_voice_stereo(&mut b, &note(62, VoiceKind::Bell, 0.46, 84), 0.11, 0.26, -0.20);
            render_voice_stereo(&mut b, &note(50, VoiceKind::Sub, 0.44, 78), 0.11, 0.18, 0.0);
            (b, 0.80, 0.82)
        }
        SoundName::YouLeave => {
            // Complete, warm 3-note sign-off (G4 -> E4 -> C4 + grounded C3 sub)
            let mut b = mk_buf(0.58);
            render_voice_stereo(&mut b, &note(67, VoiceKind::Wood, 0.48, 88), 0.0, 0.12, 0.22);
            render_voice_stereo(&mut b, &note(64, VoiceKind::Wood, 0.48, 86), 0.095, 0.14, -0.18);
            render_voice_stereo(&mut b, &note(60, VoiceKind::Bell, 0.52, 88), 0.190, 0.30, 0.10);
            render_voice_stereo(&mut b, &note(48, VoiceKind::Sub, 0.56, 86), 0.190, 0.24, 0.0);
            render_drum_stereo(&mut b, &DrumEvent { step: 0, is_hat: false, vol: 58 }, 0.190);
            (b, 0.85, 0.86)
        }
        SoundName::StreamStarted => {
            // Energetic power-up fifth + octave (D4 -> A4 -> D5) with crisp pluck + kick punch
            let mut b = mk_buf(0.62);
            render_drum_stereo(&mut b, &DrumEvent { step: 0, is_hat: false, vol: 72 }, 0.0);
            render_voice_stereo(&mut b, &note(50, VoiceKind::Sub, 0.54, 88), 0.0, 0.24, 0.0);
            render_voice_stereo(&mut b, &note(62, VoiceKind::Pluck, 0.52, 90), 0.0, 0.18, -0.24);
            render_voice_stereo(&mut b, &note(69, VoiceKind::Pluck, 0.52, 92), 0.085, 0.22, 0.24);
            render_voice_stereo(&mut b, &note(74, VoiceKind::Bell, 0.56, 94), 0.165, 0.36, 0.0);
            render_sweep_tone(&mut b, 0.16, 0.24, 62, 800.0, 4800.0, 0.32, 0.0);
            (b, 1.0, 0.88)
        }
        SoundName::StreamStopped => {
            // Smooth descending power-down (A4 -> F#4 -> D4) with closing filter
            let mut b = mk_buf(0.48);
            render_voice_stereo(&mut b, &note(69, VoiceKind::Pluck, 0.46, 86), 0.0, 0.12, 0.20);
            render_voice_stereo(&mut b, &note(66, VoiceKind::Wood, 0.44, 84), 0.085, 0.14, -0.18);
            render_sweep_tone(&mut b, 0.16, 0.20, 62, 2200.0, 340.0, 0.48, 0.0);
            render_voice_stereo(&mut b, &note(50, VoiceKind::Sub, 0.46, 82), 0.16, 0.18, 0.0);
            (b, 0.70, 0.84)
        }
        SoundName::Disconnected => {
            // Unmistakable full-bodied double low-mid knock (E3 -> Bb2)
            let mut b = mk_buf(0.54);
            render_drum_stereo(&mut b, &DrumEvent { step: 0, is_hat: false, vol: 72 }, 0.0);
            render_voice_stereo(&mut b, &note(52, VoiceKind::Pick, 0.56, 92), 0.0, 0.16, -0.18);
            render_voice_stereo(&mut b, &note(40, VoiceKind::Sub, 0.52, 86), 0.0, 0.14, 0.0);
            render_drum_stereo(&mut b, &DrumEvent { step: 0, is_hat: false, vol: 78 }, 0.17);
            render_voice_stereo(&mut b, &note(46, VoiceKind::Pick, 0.62, 94), 0.17, 0.24, 0.18);
            render_voice_stereo(&mut b, &note(34, VoiceKind::Sub, 0.58, 90), 0.17, 0.22, 0.0);
            (b, 0.60, 0.88)
        }
        SoundName::Invite => {
            // Celebratory punchy stereo fanfare (with seasonal Halloween & Christmas motifs!)
            let (month, day) = current_month_day();
            let mut b = mk_buf(0.88);
            if month == 10 {
                // Spooky minor-diminished chime (E4 -> G4 -> Bb4 -> E5)
                render_drum_stereo(&mut b, &DrumEvent { step: 0, is_hat: false, vol: 68 }, 0.0);
                render_voice_stereo(&mut b, &note(40, VoiceKind::Sub, 0.56, 88), 0.0, 0.40, 0.0);
                for (i, &p) in [64u8, 67, 70, 76].iter().enumerate() {
                    let t = i as f32 * 0.105;
                    let pan = if i % 2 == 0 { -0.28 } else { 0.28 };
                    render_voice_stereo(&mut b, &note(p, VoiceKind::Bell, 0.50, 90), t, 0.34, pan);
                }
            } else if (month == 11 && day >= 15) || month == 12 || (month == 1 && day <= 7) {
                // Warm festive sleigh-bell triad + sparkle (C5 -> E5 -> G5 -> A5 -> C6)
                render_drum_stereo(&mut b, &DrumEvent { step: 0, is_hat: false, vol: 66 }, 0.0);
                render_voice_stereo(&mut b, &note(48, VoiceKind::Sub, 0.52, 86), 0.0, 0.38, 0.0);
                for (i, &p) in [72u8, 76, 79, 81, 84].iter().enumerate() {
                    let t = i as f32 * 0.085;
                    let pan = (i as f32 - 2.0) * 0.16;
                    render_voice_stereo(&mut b, &note(p, VoiceKind::Glass, 0.48, 90), t, 0.36, pan);
                    render_voice_stereo(&mut b, &note(p.saturating_sub(12), VoiceKind::Bell, 0.32, 78), t, 0.28, -pan);
                }
            } else {
                // Warm triumphant G-major fanfare (G4 -> B4 -> D5 -> G5 + sub & kick)
                render_drum_stereo(&mut b, &DrumEvent { step: 0, is_hat: false, vol: 72 }, 0.0);
                render_voice_stereo(&mut b, &note(43, VoiceKind::Sub, 0.58, 90), 0.0, 0.36, 0.0);
                for (i, &p) in [67u8, 71, 74, 79].iter().enumerate() {
                    let t = i as f32 * 0.095;
                    let pan = if i % 2 == 0 { -0.24 } else { 0.24 };
                    render_voice_stereo(&mut b, &note(p, VoiceKind::Pluck, 0.46, 90), t, 0.24, pan);
                    render_voice_stereo(&mut b, &note(p, VoiceKind::Bell, 0.44, 88), t, 0.36, -pan);
                }
            }
            (b, 1.1, 0.88)
        }
        SoundName::Ring => {
            // Warm stereo marimba/Rhodes rhythmic call motif over soft heartbeat sub
            let mut b = mk_buf(1.85);
            for phrase in 0..2 {
                let base_t = phrase as f32 * 0.78;
                render_drum_stereo(&mut b, &DrumEvent { step: 0, is_hat: false, vol: 62 }, base_t);
                render_voice_stereo(&mut b, &note(48, VoiceKind::Sub, 0.50, 82), base_t, 0.32, 0.0);
                let seq: [(f32, u8, f32); 4] = [
                    (0.00, 72, -0.25),
                    (0.12, 76, 0.25),
                    (0.24, 79, -0.20),
                    (0.38, 84, 0.20),
                ];
                for &(dt, p, pan) in &seq {
                    render_voice_stereo(&mut b, &note(p, VoiceKind::Wood, 0.46, 88), base_t + dt, 0.20, pan);
                    render_voice_stereo(&mut b, &note(p, VoiceKind::Glass, 0.38, 84), base_t + dt, 0.28, -pan);
                }
            }
            (b, 1.05, 0.88)
        }
    };

    let mastered = Arc::new(master_stereo_bus(&mix, room_wet, peak));
    if let Ok(mut g) = cache.lock() {
        g.insert(name, mastered.clone());
    }
    mastered
}

/// Preview a preset by ID or display name (true 48 kHz stereo!). Returns `false` if deafened.
pub fn preview_preset(id_or_name: &str) -> bool {
    if sounds::is_deafened() {
        return false;
    }
    let Some(preset) = find_preset(id_or_name) else {
        return false;
    };
    let stereo = render_preset_stereo(preset);
    sounds::play_stereo_pcm_samples(stereo, 0.90, false);
    true
}

/// Downsample a preset's real rendered 48 kHz PCM into `bars` normalized peak amplitudes (`0.0..1.0`)
/// for crisp studio waveform strips in Settings → Notifications.
pub fn preset_waveform_peaks(id_or_name: &str, bars: usize) -> Vec<f32> {
    let bars = bars.max(4);
    let Some(preset) = find_preset(id_or_name) else {
        return vec![0.15; bars];
    };
    let pcm = render_preset_pcm(preset);
    if pcm.is_empty() {
        return vec![0.15; bars];
    }
    let chunk = (pcm.len() / bars).max(1);
    let mut raw = Vec::with_capacity(bars);
    let mut max_p = 0.05f32;
    for i in 0..bars {
        let start = (i * pcm.len()) / bars;
        let end = (((i + 1) * pcm.len()) / bars).max(start + 1).min(pcm.len());
        let mut peak = 0.0f32;
        let mut sum_sq = 0.0f32;
        let stride = (chunk / 64).max(1);
        let mut cnt = 0usize;
        for s in pcm[start..end].iter().step_by(stride) {
            let a = s.abs();
            if a > peak {
                peak = a;
            }
            sum_sq += a * a;
            cnt += 1;
        }
        let rms = if cnt > 0 { (sum_sq / cnt as f32).sqrt() } else { 0.0 };
        let val = peak * 0.65 + rms * 0.55;
        if val > max_p {
            max_p = val;
        }
        raw.push(val);
    }
    raw.into_iter()
        .map(|v| (v / max_p).powf(0.78).clamp(0.06, 1.0))
        .collect()
}

/// Exact rendered playback duration of a sound preset in milliseconds (for animated playhead sweep).
pub fn preset_duration_ms(id_or_name: &str) -> u64 {
    let Some(preset) = find_preset(id_or_name) else {
        return 550;
    };
    let pcm = render_preset_pcm(preset);
    ((pcm.len() as u64 * 1000) / (MIX_RATE as u64).max(1)).clamp(240, 4200)
}

/// Read the user's chosen preset ID for a notification sound slot (`messages`, `mentions`, `invites`, `calls`).
pub fn selected_preset_id(slot: &str, default_id: &'static str) -> String {
    let key = format!("notif.sound.{slot}");
    crate::stack::load_local_prefs()
        .get(&key)
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .filter(|id| find_preset(id).is_some())
        .unwrap_or_else(|| default_id.to_string())
}

pub fn save_selected_preset_id(slot: &str, preset_id: &str) {
    let key = format!("notif.sound.{slot}");
    crate::stack::save_local_pref(&key, serde_json::json!(preset_id));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_sound_kit_presets_render_distinct_non_silent_pcm() {
        let mut peaks = Vec::new();
        for p in NOTIFY_PRESETS.iter().chain(RINGTONE_PRESETS.iter()) {
            let pcm = render_preset_pcm(p);
            assert!(pcm.len() > 8_000, "preset {} too short: {}", p.id, pcm.len());
            let peak = pcm.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
            assert!(peak > 0.08, "preset {} was silent (peak={peak})", p.id);
            peaks.push((p.id, pcm.len(), peak));
        }
        // Verify distinct presets produce distinct waveforms (not the same generic chime!)
        let glassy = render_preset_pcm(find_preset("glassy").unwrap());
        let bell = render_preset_pcm(find_preset("bell").unwrap());
        let steps = render_preset_pcm(find_preset("steps").unwrap());
        assert_ne!(glassy.len(), steps.len());
        let diff: f32 = glassy
            .iter()
            .zip(bell.iter())
            .take(8_000)
            .map(|(a, b)| (a - b).abs())
            .sum();
        assert!(diff > 50.0, "Glassy and Bell presets must sound distinct (diff={diff})");
    }

    #[test]
    fn all_studio_app_sounds_render_punchy_full_stereo_without_clipping() {
        let all = [
            SoundName::Message,
            SoundName::Invite,
            SoundName::Join,
            SoundName::Leave,
            SoundName::YouLeave,
            SoundName::Ring,
            SoundName::PttPress,
            SoundName::PttRelease,
            SoundName::Mute,
            SoundName::Unmute,
            SoundName::Deafen,
            SoundName::Undeafen,
            SoundName::StreamStarted,
            SoundName::StreamStopped,
            SoundName::Disconnected,
        ];
        for name in all {
            let st = render_app_sound_stereo(name);
            assert!(st.len() >= 4_000, "sound {:?} too short: {}", name, st.len());
            let mut peak = 0.0f32;
            let mut lr_diff = 0.0f32;
            for &(l, r) in st.iter() {
                assert!(l.is_finite() && r.is_finite(), "NaN/Inf in {:?}", name);
                peak = peak.max(l.abs()).max(r.abs());
                lr_diff += (l - r).abs();
            }
            assert!(
                (0.70..=0.97).contains(&peak),
                "sound {:?} peak out of punchy studio range: {peak}",
                name
            );
            assert!(
                lr_diff > 1.0,
                "sound {:?} must have stereo width (lr_diff={lr_diff})",
                name
            );
        }
    }
}
