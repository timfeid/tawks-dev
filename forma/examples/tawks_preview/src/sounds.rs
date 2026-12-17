//! Native Web-parity Sound Events (`apps/tawks/src/lib/audio/sounds.ts`) +
//! Unified Lock-Free Multi-Track `cpal` Audio Mixer (handles ALL sample formats including `I32`/`s32le`!).
//!
//! Decodes all 20 real Web MP3 sound assets from `apps/tawks/static/audio/` via `rodio::Decoder`
//! once on first use into 48 kHz mono `f32`, then mixes active SFX + remote LiveKit audio tracks
//! cleanly onto the user's selected output device without ever locking settings inside the RT callback.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use rodio::{Decoder, Source};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const MIX_RATE: u32 = 48_000;

/// Distinguishes human voice tracks from media tracks (Lobby TV, screen share audio)
/// so smart auto-ducking only lowers media while friends are speaking, and `TvMedia`
/// gets a lip-sync pre-roll matching WebRTC video decode + GPU render latency (~220ms).
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum RemoteTrackKind {
    Voice,
    Media,
    TvMedia,
}

/// Target A/V lip-sync audio delay for `tawks-tv` music videos / live streams (220ms @ 48 kHz)
/// to match WebRTC video jitter buffer + VideoToolbox/H.264 decode + GPU vsync latency,
/// mirroring Chromium's `RtpStreamsSynchronizer`.
const TV_AV_SYNC_PREROLL_FRAMES: usize = (MIX_RATE as usize * 220) / 1000;
const TV_AV_SYNC_MAX_FRAMES: usize = (MIX_RATE as usize * 340) / 1000;

/// C1-continuous soft-knee limiter: linear up to `0.82`, then smooth `tanh` ceiling at `0.98`.
/// Continuous in both value and first derivative (`f'(0.82) = 1.0`), avoiding the crossover
/// discontinuity crunch of naive `if |x| <= t { x } else { tanh(x) }`.
#[inline]
pub fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.82;
    const HEADROOM: f32 = 0.16;
    let ax = x.abs();
    if ax <= KNEE {
        x
    } else {
        x.signum() * (KNEE + HEADROOM * ((ax - KNEE) / HEADROOM).tanh())
    }
}

#[allow(dead_code)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum SoundName {
    Message,
    Invite,
    Join,
    Leave,
    YouLeave,
    Ring,
    PttPress,
    PttRelease,
    Mute,
    Unmute,
    Deafen,
    Undeafen,
    StreamStarted,
    StreamStopped,
    Disconnected,
}

impl SoundName {
    pub fn as_str(self) -> &'static str {
        match self {
            SoundName::Message => "message",
            SoundName::Invite => "invite",
            SoundName::Join => "join",
            SoundName::Leave => "leave",
            SoundName::YouLeave => "you-leave",
            SoundName::Ring => "ring",
            SoundName::PttPress => "ptt-press",
            SoundName::PttRelease => "ptt-release",
            SoundName::Mute => "mute",
            SoundName::Unmute => "unmute",
            SoundName::Deafen => "deafen",
            SoundName::Undeafen => "undeafen",
            SoundName::StreamStarted => "stream-started",
            SoundName::StreamStopped => "stream-stopped",
            SoundName::Disconnected => "disconnected",
        }
    }

    pub fn audible_while_deafened(self) -> bool {
        matches!(self, SoundName::Deafen | SoundName::Undeafen)
    }

    fn mp3_bytes(self) -> &'static [u8] {
        match self {
            SoundName::Message => include_bytes!("../assets/audio/message-glass.mp3"),
            SoundName::Invite => seasonal_invite_bytes(),
            SoundName::Join => include_bytes!("../assets/audio/voice-join.mp3"),
            SoundName::Leave => include_bytes!("../assets/audio/voice-leave.mp3"),
            SoundName::YouLeave => include_bytes!("../assets/audio/voice-you-leave.mp3"),
            SoundName::Ring => include_bytes!("../assets/audio/call-ring.mp3"),
            SoundName::PttPress => include_bytes!("../assets/audio/ptt-press.mp3"),
            SoundName::PttRelease => include_bytes!("../assets/audio/ptt-release.mp3"),
            SoundName::Mute => include_bytes!("../assets/audio/mute.mp3"),
            SoundName::Unmute => include_bytes!("../assets/audio/unmute.mp3"),
            SoundName::Deafen => include_bytes!("../assets/audio/deafen.mp3"),
            SoundName::Undeafen => include_bytes!("../assets/audio/undeafen.mp3"),
            SoundName::StreamStarted => include_bytes!("../assets/audio/stream-started.mp3"),
            SoundName::StreamStopped => include_bytes!("../assets/audio/stream-stopped.mp3"),
            SoundName::Disconnected => include_bytes!("../assets/audio/disconnected.mp3"),
        }
    }
}

/// Match Web's `inviteFile(now)`: Halloween in Oct, Christmas Nov 15 – Jan 7, else default.
fn seasonal_invite_bytes() -> &'static [u8] {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Civil date from Unix days (Howard Hinnant algorithm)
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };

    if month == 10 {
        include_bytes!("../assets/audio/invite-halloween.mp3")
    } else if (month == 11 && day >= 15) || month == 12 || (month == 1 && day <= 7) {
        include_bytes!("../assets/audio/invite-christmas.mp3")
    } else {
        include_bytes!("../assets/audio/invite-default.mp3")
    }
}

struct ActiveSfx {
    samples: Arc<Vec<(f32, f32)>>,
    pos: usize,
    gain: f32,
    audible_while_deafened: bool,
}

struct RtRemoteTrack {
    kind: RemoteTrackKind,
    rx: rtrb::Consumer<(f32, f32)>,
    primed: bool,
}

enum MixerCmd {
    PlaySfx(ActiveSfx),
    AddTrack {
        key: String,
        kind: RemoteTrackKind,
        rx: rtrb::Consumer<(f32, f32)>,
    },
    RemoveTrack(String),
    ClearAllTracks,
}

/// Real-time mixer state owned exclusively by the audio output callback (zero mutex locks!).
struct RtMixerCore {
    sfx: Vec<ActiveSfx>,
    tracks: HashMap<String, RtRemoteTrack>,
    voice_env: f32,
    duck_gain: f32,
}

impl Default for RtMixerCore {
    fn default() -> Self {
        Self {
            sfx: Vec::new(),
            tracks: HashMap::new(),
            voice_env: 0.0,
            duck_gain: 1.0,
        }
    }
}

impl RtMixerCore {
    fn apply_cmd(&mut self, cmd: MixerCmd) {
        match cmd {
            MixerCmd::PlaySfx(s) => {
                if self.sfx.len() >= 12 {
                    self.sfx.remove(0);
                }
                self.sfx.push(s);
            }
            MixerCmd::AddTrack { key, kind, rx } => {
                let primed = kind != RemoteTrackKind::TvMedia;
                self.tracks.insert(key, RtRemoteTrack { kind, rx, primed });
            }
            MixerCmd::RemoveTrack(key) => {
                self.tracks.remove(&key);
            }
            MixerCmd::ClearAllTracks => {
                self.tracks.clear();
            }
        }
    }

    #[inline]
    fn is_idle_silent(&self) -> bool {
        self.sfx.is_empty()
            && self.tracks.is_empty()
            && self.voice_env < 1e-5
            && (self.duck_gain - 1.0).abs() < 1e-4
    }

    /// Mix one 48 kHz stereo output frame `(L, R)` with smart voice-triggered media auto-ducking
    /// and C1-continuous soft-knee limiting.
    #[inline]
    fn mix_one_48k_frame(&mut self, deaf: bool, master: f32, auto_duck: bool) -> (f32, f32) {
        let mut sfx_l = 0.0f32;
        let mut sfx_r = 0.0f32;
        let mut i = 0;
        while i < self.sfx.len() {
            let sfx = &mut self.sfx[i];
            if sfx.pos < sfx.samples.len() {
                let (sl, sr) = sfx.samples[sfx.pos];
                sfx.pos += 1;
                if !deaf || sfx.audible_while_deafened {
                    sfx_l += sl * sfx.gain;
                    sfx_r += sr * sfx.gain;
                }
                i += 1;
            } else {
                self.sfx.swap_remove(i);
            }
        }

        let mut voice_l = 0.0f32;
        let mut voice_r = 0.0f32;
        let mut media_l = 0.0f32;
        let mut media_r = 0.0f32;

        for tr in self.tracks.values_mut() {
            if tr.kind == RemoteTrackKind::TvMedia {
                let avail = tr.rx.slots();
                if !tr.primed {
                    if avail < TV_AV_SYNC_PREROLL_FRAMES {
                        continue;
                    }
                    tr.primed = true;
                } else if avail == 0 {
                    // Track starved (e.g., track switch / seek) -> re-prime to stay in A/V sync
                    tr.primed = false;
                    continue;
                } else if avail > TV_AV_SYNC_MAX_FRAMES {
                    // Gently trim excess backlog above 340ms so audio never lags behind video
                    let _ = tr.rx.pop();
                }
            }
            if let Ok((l, r)) = tr.rx.pop() {
                if !deaf {
                    match tr.kind {
                        RemoteTrackKind::Voice => {
                            voice_l += l;
                            voice_r += r;
                        }
                        RemoteTrackKind::Media | RemoteTrackKind::TvMedia => {
                            media_l += l;
                            media_r += r;
                        }
                    }
                }
            }
        }

        // Smooth envelope follower on remote voice energy (~10ms attack, ~120ms decay)
        let v_level = voice_l.abs().max(voice_r.abs());
        if v_level > self.voice_env {
            self.voice_env = self.voice_env * 0.996 + v_level * 0.004;
        } else {
            self.voice_env = self.voice_env * 0.9997;
        }

        // Auto-duck Lobby TV & screen-share media by ~7.5 dB (0.42x) while friends speak
        let target_duck = if auto_duck && !deaf && self.voice_env > 0.015 {
            0.42f32
        } else {
            1.0f32
        };
        let duck_coeff = if target_duck < self.duck_gain {
            0.0008 // ~25 ms smooth dip
        } else {
            0.00006 // ~350 ms smooth swell back up
        };
        self.duck_gain += (target_duck - self.duck_gain) * duck_coeff;

        let mix_l = (sfx_l + voice_l + media_l * self.duck_gain) * master;
        let mix_r = (sfx_r + voice_r + media_r * self.duck_gain) * master;
        (soft_limit(mix_l), soft_limit(mix_r))
    }
}

/// Non-RT producer hub: holds SPSC ring producers for each active remote track + the command ring.
struct ProducerHub {
    cmd_tx: rtrb::Producer<MixerCmd>,
    cmd_rx: Option<rtrb::Consumer<MixerCmd>>,
    tracks: HashMap<String, (RemoteTrackKind, rtrb::Producer<(f32, f32)>)>,
}

impl ProducerHub {
    fn new() -> Self {
        let (cmd_tx, cmd_rx) = rtrb::RingBuffer::new(256);
        Self {
            cmd_tx,
            cmd_rx: Some(cmd_rx),
            tracks: HashMap::new(),
        }
    }

    /// Recreate the command channel when an output device stream is hot-swapped.
    fn take_or_reset_cmd_rx(&mut self) -> rtrb::Consumer<MixerCmd> {
        if let Some(rx) = self.cmd_rx.take() {
            return rx;
        }
        let (cmd_tx, cmd_rx) = rtrb::RingBuffer::new(256);
        self.cmd_tx = cmd_tx;
        // Force existing tracks to re-register fresh SPSC rings on the next incoming frame
        self.tracks.clear();
        cmd_rx
    }
}

static MIXER_STARTED: AtomicBool = AtomicBool::new(false);
static OUTPUT_GEN: AtomicU64 = AtomicU64::new(1);
static OUTPUT_WAKE: OnceLock<(Mutex<u64>, std::sync::Condvar)> = OnceLock::new();
static OUTPUT_VOL_BITS: AtomicU32 = AtomicU32::new(0x3f4c_cccd); // 0.80f32 default
static SOUNDS_DEAFENED: AtomicBool = AtomicBool::new(false);
static AUTO_DUCKING: AtomicBool = AtomicBool::new(true);

static PRODUCER_HUB: OnceLock<Arc<Mutex<ProducerHub>>> = OnceLock::new();
static DECODED_CACHE: OnceLock<Mutex<HashMap<SoundName, Arc<Vec<f32>>>>> = OnceLock::new();
static COOLDOWNS: OnceLock<Mutex<HashMap<&'static str, Instant>>> = OnceLock::new();
static PLAYED_LOG: OnceLock<Mutex<Vec<SoundName>>> = OnceLock::new();

fn hub() -> Arc<Mutex<ProducerHub>> {
    PRODUCER_HUB
        .get_or_init(|| Arc::new(Mutex::new(ProducerHub::new())))
        .clone()
}

pub fn set_output_volume(percent: f32) {
    let gain = (percent / 100.0).clamp(0.0, 1.5);
    OUTPUT_VOL_BITS.store(gain.to_bits(), Ordering::Relaxed);
}

pub fn output_volume_gain() -> f32 {
    f32::from_bits(OUTPUT_VOL_BITS.load(Ordering::Relaxed)).clamp(0.0, 1.5)
}

pub fn set_auto_ducking(enabled: bool) {
    AUTO_DUCKING.store(enabled, Ordering::Relaxed);
}

pub fn is_auto_ducking() -> bool {
    AUTO_DUCKING.load(Ordering::Relaxed)
}

fn output_wake() -> &'static (Mutex<u64>, std::sync::Condvar) {
    OUTPUT_WAKE.get_or_init(|| (Mutex::new(0), std::sync::Condvar::new()))
}

pub fn notify_output_device_changed() {
    OUTPUT_GEN.fetch_add(1, Ordering::SeqCst);
    let (lock, cvar) = output_wake();
    if let Ok(mut g) = lock.lock() {
        *g = g.wrapping_add(1);
        cvar.notify_all();
    }
}

pub fn set_deafened(deafened: bool) {
    SOUNDS_DEAFENED.store(deafened, Ordering::Relaxed);
}

pub fn is_deafened() -> bool {
    SOUNDS_DEAFENED.load(Ordering::Relaxed)
}

/// Decode an embedded MP3 into 48 kHz mono `f32` samples (cached after first decode).
pub fn decode_sound(name: SoundName) -> Option<Arc<Vec<f32>>> {
    let cache = DECODED_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(buf) = g.get(&name) {
            return Some(buf.clone());
        }
    }

    let cursor = Cursor::new(name.mp3_bytes());
    let dec = Decoder::new_mp3(cursor).ok()?;
    let sr = dec.sample_rate().max(8_000);
    let ch = (dec.channels() as usize).max(1);
    let raw_i16: Vec<i16> = dec.collect();
    if raw_i16.is_empty() {
        return None;
    }

    // Mix down to mono f32
    let mut mono = Vec::with_capacity(raw_i16.len() / ch + 1);
    for frame in raw_i16.chunks(ch) {
        let sum: f32 = frame.iter().map(|&s| s as f32 / 32768.0).sum();
        mono.push(sum / frame.len() as f32);
    }

    // Linearly resample to MIX_RATE (48 kHz)
    let resampled = resample_mono_f32(&mono, sr, MIX_RATE);
    let arc = Arc::new(resampled);
    if let Ok(mut g) = cache.lock() {
        g.insert(name, arc.clone());
    }
    Some(arc)
}

pub fn resample_mono_f32(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if input.is_empty() || from_rate == 0 || from_rate == to_rate {
        return input.to_vec();
    }
    let ratio = to_rate as f64 / from_rate as f64;
    let out_len = ((input.len() as f64) * ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = (i as f64) / ratio;
        let idx = (src_pos as usize).min(input.len() - 1);
        let next = (idx + 1).min(input.len() - 1);
        let frac = (src_pos - idx as f64) as f32;
        out.push(input[idx] * (1.0 - frac) + input[next] * frac);
    }
    out
}

/// Play a Web sound event by name, respecting deafened state and optional cooldown.
pub fn play_named_sound_with_cooldown(
    name: SoundName,
    cooldown: Option<(&'static str, u64)>,
) {
    if is_deafened() && !name.audible_while_deafened() {
        return;
    }
    // Honor Settings -> Notifications sound toggles in live runs
    if !cfg!(test) {
        let allowed = match name {
            SoundName::Message => crate::stack::get_local_pref_bool("notif.messages", true),
            SoundName::Invite => crate::stack::get_local_pref_bool("notif.invites", true),
            SoundName::Ring => crate::stack::get_local_pref_bool("notif.calls", true),
            _ => true,
        };
        if !allowed {
            return;
        }
    }
    if let Some((key, ms)) = cooldown {
        let map = COOLDOWNS.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut g) = map.lock() {
            let now = Instant::now();
            if let Some(prev) = g.get(key) {
                if now.duration_since(*prev) < Duration::from_millis(ms) {
                    return;
                }
            }
            g.insert(key, now);
        }
    }

    if let Ok(mut log) = PLAYED_LOG.get_or_init(|| Mutex::new(Vec::new())).lock() {
        log.push(name);
        if log.len() > 64 {
            log.remove(0);
        }
    }

    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }

    ensure_audio_mixer();
    forma_core::spawn_bg(move || {
        // Play our studio-mastered, punchy/full 48 kHz stereo SFX bank (honoring any custom
        // Sound Kit preset selected in Settings -> Notifications).
        let samples = crate::sound_kit::render_app_sound_stereo(name);
        let h = hub();
        let mut g = h.lock().unwrap_or_else(|e| e.into_inner());
        let _ = g.cmd_tx.push(MixerCmd::PlaySfx(ActiveSfx {
            samples,
            pos: 0,
            gain: 0.90,
            audible_while_deafened: name.audible_while_deafened(),
        }));
    });
}

pub fn play_named_sound(name: SoundName) {
    play_named_sound_with_cooldown(name, None);
}

/// Shared by self-join and other members joining (1500ms cooldown, matching Web `playJoinSound`).
pub fn play_join_sound() {
    play_named_sound_with_cooldown(SoundName::Join, Some(("join", 1500)));
}

/// Stream started / stopped (500ms cooldown, matching Web `browser.svelte.ts`).
pub fn play_stream_sound(started: bool) {
    let name = if started {
        SoundName::StreamStarted
    } else {
        SoundName::StreamStopped
    };
    play_named_sound_with_cooldown(name, Some((name.as_str(), 500)));
}

/// Lobby activity started / ended (1500ms cooldown, matching Web `playActivitySound`).
pub fn play_activity_sound(started: bool) {
    let name = if started {
        SoundName::StreamStarted
    } else {
        SoundName::StreamStopped
    };
    play_named_sound_with_cooldown(name, Some(("activity", 1500)));
}

/// New chat message chime (600ms cooldown).
pub fn play_message_sound() {
    play_named_sound_with_cooldown(SoundName::Message, Some(("message", 600)));
}

/// Push-to-talk press/release chime.
#[allow(dead_code)]
pub fn play_ptt_sound(down: bool) {
    play_named_sound(if down {
        SoundName::PttPress
    } else {
        SoundName::PttRelease
    });
}

/// Push a pre-rendered 48 kHz stereo `f32` SFX buffer directly into the universal output mixer.
pub fn play_stereo_pcm_samples(
    samples: Arc<Vec<(f32, f32)>>,
    gain: f32,
    audible_while_deafened: bool,
) {
    if samples.is_empty() {
        return;
    }
    if is_deafened() && !audible_while_deafened {
        return;
    }
    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    ensure_audio_mixer();
    let h = hub();
    let mut g = h.lock().unwrap_or_else(|e| e.into_inner());
    let _ = g.cmd_tx.push(MixerCmd::PlaySfx(ActiveSfx {
        samples,
        pos: 0,
        gain: gain.clamp(0.0, 1.5),
        audible_while_deafened,
    }));
}

/// Push a pre-rendered 48 kHz mono `f32` SFX buffer directly into the universal output mixer.
#[allow(dead_code)]
pub fn play_pcm_samples(samples: Arc<Vec<f32>>, gain: f32, audible_while_deafened: bool) {
    if samples.is_empty() {
        return;
    }
    let stereo: Vec<(f32, f32)> = samples.iter().map(|&s| (s, s)).collect();
    play_stereo_pcm_samples(Arc::new(stereo), gain, audible_while_deafened);
}

/// Studio stereo test chime pushed through the exact same universal output mixer.
pub fn play_test_chime() {
    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    let stereo = crate::sound_kit::render_app_sound_stereo(SoundName::Join);
    play_stereo_pcm_samples(stereo, 0.92, true);
}

/// Push normalized 48 kHz stereo `(L, R)` frames for a specific remote LiveKit audio track
/// into its lock-free `rtrb` SPSC ring buffer (zero RT mutex contention).
pub fn push_remote_audio_stereo(track_key: &str, kind: RemoteTrackKind, frames_48k: &[(f32, f32)]) {
    if frames_48k.is_empty() {
        return;
    }
    ensure_audio_mixer();
    let h = hub();
    let mut g = h.lock().unwrap_or_else(|e| e.into_inner());
    let needs_new = match g.tracks.get(track_key) {
        Some((prev_kind, prod)) => *prev_kind != kind || prod.is_abandoned(),
        None => true,
    };
    if needs_new {
        // Bound jitter buffer: ~1000 ms for lip-synced TV media (220ms pre-roll + headroom),
        // ~250 ms for low-latency voice / generic media tracks.
        let cap = if kind == RemoteTrackKind::TvMedia {
            48_000
        } else {
            12_000
        };
        let (prod, cons) = rtrb::RingBuffer::new(cap);
        let _ = g.cmd_tx.push(MixerCmd::AddTrack {
            key: track_key.to_string(),
            kind,
            rx: cons,
        });
        g.tracks.insert(track_key.to_string(), (kind, prod));
    }
    if let Some((_, prod)) = g.tracks.get_mut(track_key) {
        for &frame in frames_48k {
            if prod.push(frame).is_err() {
                break;
            }
        }
    }
}

/// Push normalized 48 kHz mono `f32` audio samples for a specific remote LiveKit voice track.
pub fn push_remote_audio(track_key: &str, samples_48k: &[f32]) {
    if samples_48k.is_empty() {
        return;
    }
    let stereo: Vec<(f32, f32)> = samples_48k.iter().map(|&s| (s, s)).collect();
    push_remote_audio_stereo(track_key, RemoteTrackKind::Voice, &stereo);
}

pub fn remove_remote_audio(track_key: &str) {
    let h = hub();
    let mut g = h.lock().unwrap_or_else(|e| e.into_inner());
    g.tracks.remove(track_key);
    let _ = g.cmd_tx.push(MixerCmd::RemoveTrack(track_key.to_string()));
}

pub fn clear_all_remote_audio() {
    let h = hub();
    let mut g = h.lock().unwrap_or_else(|e| e.into_inner());
    g.tracks.clear();
    let _ = g.cmd_tx.push(MixerCmd::ClearAllTracks);
}

#[cfg(test)]
pub fn take_played_log() -> Vec<SoundName> {
    PLAYED_LOG
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default()
}

#[cfg(test)]
pub fn reset_for_tests() {
    SOUNDS_DEAFENED.store(false, Ordering::Relaxed);
    if let Ok(mut g) = COOLDOWNS.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        g.clear();
    }
    let _ = take_played_log();
    clear_all_remote_audio();
}

fn find_best_output_device(host: &cpal::Host, desired: &str) -> Option<cpal::Device> {
    if !desired.is_empty() && !desired.eq_ignore_ascii_case("default") {
        if let Ok(mut devs) = host.output_devices() {
            if let Some(d) = devs.find(|d| d.name().ok().as_deref() == Some(desired)) {
                return Some(d);
            }
        }
    }
    if let Some(d) = host.default_output_device() {
        return Some(d);
    }
    // Fallback: look for pipewire / pulse / default ALSA device
    if let Ok(devs) = host.output_devices() {
        let list: Vec<cpal::Device> = devs.collect();
        for pref in ["pipewire", "pulse", "default"] {
            if let Some(d) = list
                .iter()
                .find(|d| d.name().ok().is_some_and(|n| n.eq_ignore_ascii_case(pref)))
            {
                return Some(d.clone());
            }
        }
        return list.into_iter().next();
    }
    None
}

fn build_typed_mixer_stream<T: SizedSample + FromSample<f32>>(
    dev: &cpal::Device,
    cfg: &cpal::StreamConfig,
    mut cmd_rx: rtrb::Consumer<MixerCmd>,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let channels = cfg.channels.max(1) as usize;
    let out_sr = cfg.sample_rate.0.max(8_000) as f32;
    let step = (MIX_RATE as f32 / out_sr).clamp(0.25, 4.0);
    let mut frac = 0.0f32;
    let mut prev_lr = (0.0f32, 0.0f32);
    let mut cur_lr = (0.0f32, 0.0f32);
    let mut core = RtMixerCore::default();
    let mut was_idle_silent = false;

    // Real-time output callback: ZERO mutex locks, true 48 kHz stereo mixing, linear interpolation
    // resampling for non-48 kHz headphones/DACs, smart voice-triggered media auto-ducking,
    // C1-continuous soft-knee limiting, and mono AEC3 render reference feed.
    dev.build_output_stream(
        cfg,
        move |data: &mut [T], _| {
            while let Ok(cmd) = cmd_rx.pop() {
                core.apply_cmd(cmd);
            }
            if core.is_idle_silent() {
                data.fill(T::EQUILIBRIUM);
                prev_lr = (0.0, 0.0);
                cur_lr = (0.0, 0.0);
                if !was_idle_silent {
                    was_idle_silent = true;
                    crate::aec::clear_render_rms_idle();
                }
                return;
            }
            was_idle_silent = false;
            let deaf = SOUNDS_DEAFENED.load(Ordering::Relaxed);
            let master = f32::from_bits(OUTPUT_VOL_BITS.load(Ordering::Relaxed)).clamp(0.0, 1.5);
            let auto_duck = AUTO_DUCKING.load(Ordering::Relaxed);
            let mut aec_ref = [0.0f32; 256];
            let mut aec_len = 0usize;

            for frame in data.chunks_mut(channels) {
                frac += step;
                while frac >= 1.0 {
                    frac -= 1.0;
                    prev_lr = cur_lr;
                    cur_lr = core.mix_one_48k_frame(deaf, master, auto_duck);
                    aec_ref[aec_len] = (cur_lr.0 + cur_lr.1) * 0.5;
                    aec_len += 1;
                    if aec_len == aec_ref.len() {
                        crate::aec::push_render_48k_mono(&aec_ref[..aec_len]);
                        aec_len = 0;
                    }
                }
                // Linear interpolation eliminates zero-order-hold aliasing hiss on 44.1 kHz devices
                let t = frac.clamp(0.0, 1.0);
                let out_l = (prev_lr.0 + (cur_lr.0 - prev_lr.0) * t).clamp(-0.98, 0.98);
                let out_r = (prev_lr.1 + (cur_lr.1 - prev_lr.1) * t).clamp(-0.98, 0.98);
                if channels == 1 {
                    frame[0] = T::from_sample((out_l + out_r) * 0.5);
                } else {
                    for (ci, ch) in frame.iter_mut().enumerate() {
                        *ch = T::from_sample(if ci % 2 == 0 { out_l } else { out_r });
                    }
                }
            }
            if aec_len > 0 {
                crate::aec::push_render_48k_mono(&aec_ref[..aec_len]);
            }
        },
        |e| eprintln!("[audio/cpal] output stream error: {e}"),
        None,
    )
}

/// Start the persistent universal output audio mixer (idempotent).
/// Automatically handles ALL `cpal::SampleFormat`s (`F32`, `I16`, `I32`, `U16`, `U32`, `F64`, etc.)
/// and hot-swaps output devices when changed in Voice Settings.
pub fn ensure_audio_mixer() {
    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    if MIXER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    // Sync initial volume & auto-ducking from persisted voice settings before opening the stream
    let init_vs = crate::voice::load_settings();
    set_output_volume(init_vs.output_volume);
    set_auto_ducking(init_vs.auto_ducking);

    let hub_arc = hub();
    forma_core::spawn_bg(move || {
        loop {
            let gen = OUTPUT_GEN.load(Ordering::SeqCst);
            let cfg_snap = crate::voice::load_settings();
            set_output_volume(cfg_snap.output_volume);
            set_auto_ducking(cfg_snap.auto_ducking);

            let host = cpal::default_host();
            let Some(dev) = find_best_output_device(&host, &cfg_snap.output_device) else {
                eprintln!("[audio] no output device available; retrying in 2s");
                std::thread::sleep(Duration::from_secs(2));
                continue;
            };
            let dev_name = dev.name().unwrap_or_else(|_| "unknown".into());
            let Ok(out_cfg) = dev.default_output_config() else {
                eprintln!("[audio] could not query default_output_config for '{dev_name}'");
                std::thread::sleep(Duration::from_secs(2));
                continue;
            };
            let fmt = out_cfg.sample_format();
            let sr = out_cfg.sample_rate().0;
            let ch = out_cfg.channels();
            let stream_cfg: cpal::StreamConfig = out_cfg.into();
            let cmd_rx = hub_arc
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take_or_reset_cmd_rx();

            let stream_res = match fmt {
                SampleFormat::F32 => build_typed_mixer_stream::<f32>(&dev, &stream_cfg, cmd_rx),
                SampleFormat::I16 => build_typed_mixer_stream::<i16>(&dev, &stream_cfg, cmd_rx),
                SampleFormat::I32 => build_typed_mixer_stream::<i32>(&dev, &stream_cfg, cmd_rx),
                SampleFormat::U16 => build_typed_mixer_stream::<u16>(&dev, &stream_cfg, cmd_rx),
                SampleFormat::U32 => build_typed_mixer_stream::<u32>(&dev, &stream_cfg, cmd_rx),
                SampleFormat::F64 => build_typed_mixer_stream::<f64>(&dev, &stream_cfg, cmd_rx),
                SampleFormat::I8 => build_typed_mixer_stream::<i8>(&dev, &stream_cfg, cmd_rx),
                SampleFormat::U8 => build_typed_mixer_stream::<u8>(&dev, &stream_cfg, cmd_rx),
                SampleFormat::I64 => build_typed_mixer_stream::<i64>(&dev, &stream_cfg, cmd_rx),
                SampleFormat::U64 => build_typed_mixer_stream::<u64>(&dev, &stream_cfg, cmd_rx),
                other => {
                    eprintln!("[audio] unsupported sample format {other:?} on '{dev_name}'");
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                }
            };

            match stream_res {
                Ok(stream) => {
                    if let Err(e) = stream.play() {
                        eprintln!("[audio] stream.play() failed on '{dev_name}': {e}");
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                    eprintln!("[audio] mixer opened '{dev_name}' ({sr}Hz, {ch}ch, {fmt:?})");
                    while OUTPUT_GEN.load(Ordering::SeqCst) == gen {
                        let (lock, cvar) = output_wake();
                        let g = lock.lock().unwrap_or_else(|e| e.into_inner());
                        let _g = cvar.wait(g);
                    }
                }
                Err(e) => {
                    eprintln!("[audio] failed to build output stream on '{dev_name}' ({fmt:?}): {e}");
                    std::thread::sleep(Duration::from_secs(2));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_web_mp3_sounds_decode_to_48k_pcm() {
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
        for s in all {
            let pcm = decode_sound(s).unwrap_or_else(|| panic!("failed to decode {:?}", s));
            assert!(
                pcm.len() > 1000,
                "expected non-trivial 48kHz PCM for {:?}, got {} samples",
                s,
                pcm.len()
            );
            let peak = pcm.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
            assert!(peak > 0.01, "decoded sound {:?} was silent (peak={peak})", s);
        }
    }

    #[test]
    fn deafen_blocks_non_deafen_sounds_and_allows_deafen_toggles() {
        reset_for_tests();
        set_deafened(true);
        play_named_sound(SoundName::Join);
        play_named_sound(SoundName::Message);
        play_named_sound(SoundName::Deafen);
        play_named_sound(SoundName::Undeafen);
        let played = take_played_log();
        assert_eq!(played, vec![SoundName::Deafen, SoundName::Undeafen]);
        set_deafened(false);
    }

    #[test]
    fn remote_audio_tracks_mix_independently() {
        reset_for_tests();
        push_remote_audio("track-a", &[0.25; 480]);
        push_remote_audio("track-b", &[0.30; 480]);
        {
            let h = hub();
            let g = h.lock().unwrap();
            assert_eq!(g.tracks.len(), 2);
            assert!(g.tracks.contains_key("track-a"));
            assert!(g.tracks.contains_key("track-b"));
        }
        remove_remote_audio("track-a");
        {
            let h = hub();
            let g = h.lock().unwrap();
            assert_eq!(g.tracks.len(), 1);
            assert!(g.tracks.contains_key("track-b"));
        }
        clear_all_remote_audio();
    }

    #[test]
    fn soft_limiter_is_monotonic_and_c1_continuous_at_knee() {
        let mut prev = -1.0f32;
        for step in -300..=300 {
            let x = step as f32 / 100.0;
            let y = soft_limit(x);
            assert!(y.abs() <= 0.9801, "soft_limit({x}) = {y} exceeded ceiling");
            assert!(y >= prev - 1e-6, "non-monotonic jump at x={x}: {prev} -> {y}");
            prev = y;
        }
        // Check continuity right across the 0.82 knee (no step discontinuity!)
        let below = soft_limit(0.819);
        let at = soft_limit(0.820);
        let above = soft_limit(0.821);
        assert!((at - below - 0.001).abs() < 1e-4);
        assert!((above - at - 0.001).abs() < 1e-4);
    }

    #[test]
    fn stereo_media_preserves_lr_and_ducks_when_voice_speaks() {
        let mut core = RtMixerCore::default();
        let (mut media_tx, media_rx) = rtrb::RingBuffer::new(4096);
        let (mut voice_tx, voice_rx) = rtrb::RingBuffer::new(4096);
        core.apply_cmd(MixerCmd::AddTrack {
            key: "tv".into(),
            kind: RemoteTrackKind::Media,
            rx: media_rx,
        });
        core.apply_cmd(MixerCmd::AddTrack {
            key: "alice".into(),
            kind: RemoteTrackKind::Voice,
            rx: voice_rx,
        });

        // 1. Stereo media only: L = +0.5, R = -0.25 -> preserves stereo separation at full gain
        for _ in 0..10 {
            let _ = media_tx.push((0.5, -0.25));
        }
        let (l0, r0) = core.mix_one_48k_frame(false, 1.0, true);
        assert!((l0 - 0.5).abs() < 0.01 && (r0 - (-0.25)).abs() < 0.01);

        // 2. Voice speaks loudly alongside media for ~80 ms -> media ducks toward ~0.42x
        for _ in 0..3840 {
            let _ = media_tx.push((0.4, 0.0));
            let _ = voice_tx.push((0.0, 0.3));
        }
        let mut last_l = 0.0;
        for _ in 0..3840 {
            let (l, _r) = core.mix_one_48k_frame(false, 1.0, true);
            last_l = l;
        }
        assert!(
            last_l < 0.24,
            "expected media channel L to duck well below 0.40 when voice is active, got {last_l}"
        );
    }
}
