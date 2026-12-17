//! Real-time WebRTC AEC3 Acoustic Echo Cancellation (`libwebrtc::native::apm::AudioProcessingModule`).
//!
//! Uses a wait-free atomic SPSC ring buffer from the real-time `sounds.rs` 48 kHz output callback
//! (zero `try_lock` drops, zero mutex contention) to feed `process_reverse_stream`, and runs
//! `process_stream` on raw unclipped 48 kHz microphone capture frames in `voice.rs` before gain,
//! DPDFNet/RNNoise, and the VAD gate.
//!
//! On macOS, when Apple's native `kAudioUnitSubType_VoiceProcessingIO` hardware AEC is active,
//! hardware AEC cancels all system-wide speaker output directly in CoreAudio and software AEC3
//! simply tracks the speaker reference level and drains the ring cleanly.

use libwebrtc::native::apm::AudioProcessingModule;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI16, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

pub const AEC_SAMPLE_RATE: i32 = 48_000;
pub const AEC_CHANNELS: i32 = 1;
/// 10 ms frame at 48 kHz mono (exact frame size required by WebRTC APM).
pub const AEC_FRAME_SAMPLES: usize = 480;
/// Power-of-two capacity (~341 ms at 48 kHz) for wait-free atomic ring.
const RING_CAP: usize = 16_384;
const RING_MASK: usize = RING_CAP - 1;
/// If render backlog exceeds 120 ms (e.g., mic was paused while speaker played),
/// trim to the freshest 30 ms so AEC3 never receives stale bursts.
const MAX_FRESH_RENDER_SAMPLES: usize = AEC_FRAME_SAMPLES * 12;
const TRIM_TARGET_RENDER_SAMPLES: usize = AEC_FRAME_SAMPLES * 3;
/// Conservative positive delay hint (ms). WebRTC AEC3's internal delay estimator searches
/// the full causal range around this hint without risking non-causal under-run.
const DEFAULT_STREAM_DELAY_MS: i32 = 25;

struct AtomicRenderRing {
    buf: Box<[AtomicI16]>,
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl AtomicRenderRing {
    fn new() -> Self {
        let mut v = Vec::with_capacity(RING_CAP);
        for _ in 0..RING_CAP {
            v.push(AtomicI16::new(0));
        }
        Self {
            buf: v.into_boxed_slice(),
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    fn push_slice(&self, samples: &[f32]) {
        let mut head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        let free = RING_CAP.saturating_sub(head.wrapping_sub(tail));
        let count = samples.len().min(free);
        for &s in &samples[..count] {
            self.buf[head & RING_MASK].store(f32_to_i16(s), Ordering::Relaxed);
            head = head.wrapping_add(1);
        }
        self.head.store(head, Ordering::Release);
    }

    fn available(&self) -> usize {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Relaxed);
        head.wrapping_sub(tail)
    }

    fn trim_to(&self, keep: usize) {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Relaxed);
        let avail = head.wrapping_sub(tail);
        if avail > keep {
            let new_tail = head.wrapping_sub(keep);
            self.tail.store(new_tail, Ordering::Release);
        }
    }

    fn pop_frame(&self, dst: &mut [i16; AEC_FRAME_SAMPLES]) -> bool {
        let head = self.head.load(Ordering::Acquire);
        let mut tail = self.tail.load(Ordering::Relaxed);
        if head.wrapping_sub(tail) < AEC_FRAME_SAMPLES {
            return false;
        }
        for slot in dst.iter_mut() {
            *slot = self.buf[tail & RING_MASK].load(Ordering::Relaxed);
            tail = tail.wrapping_add(1);
        }
        self.tail.store(tail, Ordering::Release);
        true
    }

    fn drain_all(&self) {
        let head = self.head.load(Ordering::Acquire);
        self.tail.store(head, Ordering::Release);
    }
}

static RENDER_RING: OnceLock<AtomicRenderRing> = OnceLock::new();
static CAPTURE_AEC: OnceLock<Mutex<AecEngine>> = OnceLock::new();
static HARDWARE_AEC_ACTIVE: AtomicBool = AtomicBool::new(false);
static RENDER_RMS_BITS: AtomicU32 = AtomicU32::new(0);
static AEC_ERLE_DB_BITS: AtomicU32 = AtomicU32::new(0);

fn render_ring() -> &'static AtomicRenderRing {
    RENDER_RING.get_or_init(AtomicRenderRing::new)
}

#[inline]
fn f32_to_i16(s: f32) -> i16 {
    (s.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

#[inline]
fn i16_to_f32(s: i16) -> f32 {
    (s as f32) / 32768.0
}

pub fn set_hardware_aec_active(active: bool) {
    HARDWARE_AEC_ACTIVE.store(active, Ordering::Relaxed);
    if active {
        AEC_ERLE_DB_BITS.store(0.0f32.to_bits(), Ordering::Relaxed);
    }
}

pub fn is_hardware_aec_active() -> bool {
    HARDWARE_AEC_ACTIVE.load(Ordering::Relaxed)
}

/// Latest smoothed speaker reference RMS (0.0..1.0) from `sounds.rs` for the Voice Scope visualizer.
pub fn current_render_rms() -> f32 {
    f32::from_bits(RENDER_RMS_BITS.load(Ordering::Relaxed))
}

/// Latest smoothed Echo Return Loss Enhancement in dB (>= 0.0) when software AEC3 is attenuating echo.
pub fn current_erle_db() -> f32 {
    f32::from_bits(AEC_ERLE_DB_BITS.load(Ordering::Relaxed))
}

/// Called by `sounds.rs` when the output mixer transitions to pure idle silence so
/// software AEC3 knows speakers are silent without pushing zero-filled buffers at 48 kHz.
pub fn clear_render_rms_idle() {
    RENDER_RMS_BITS.store(0, Ordering::Relaxed);
}

/// Push 48 kHz mono mixed speaker samples into the wait-free AEC3 far-end reference ring buffer.
/// Lock-free and allocation-free — safe to call directly from the real-time `cpal` output callback.
pub fn push_render_48k_mono(samples: &[f32]) {
    if samples.is_empty() {
        return;
    }
    let mut sum_sq = 0.0f32;
    for &s in samples {
        sum_sq += s * s;
    }
    let rms = (sum_sq / samples.len() as f32).sqrt();
    let prev = f32::from_bits(RENDER_RMS_BITS.load(Ordering::Relaxed));
    let smooth = if rms > prev {
        prev * 0.35 + rms * 0.65
    } else {
        prev * 0.85 + rms * 0.15
    };
    RENDER_RMS_BITS.store(smooth.to_bits(), Ordering::Relaxed);

    render_ring().push_slice(samples);
}

pub struct AecEngine {
    apm: AudioProcessingModule,
    cap_in: VecDeque<i16>,
    cap_out: VecDeque<f32>,
    erle_db_smooth: f32,
    silent_render_frames: u32,
}

impl AecEngine {
    pub fn new() -> Self {
        // Enable WebRTC AEC3 echo canceller + high-pass filter; leave NS & AGC2 off here
        // because `voice::DspProcessor` handles DPDFNet/RNNoise/VAD and AGC according to user settings.
        let apm = AudioProcessingModule::new(true, false, true, false);
        Self {
            apm,
            cap_in: VecDeque::with_capacity(AEC_FRAME_SAMPLES * 4),
            cap_out: VecDeque::with_capacity(AEC_FRAME_SAMPLES * 4),
            erle_db_smooth: 0.0,
            silent_render_frames: 0,
        }
    }

    pub fn feed_render_frames(&mut self, frames_i16: &mut [i16]) {
        let usable = (frames_i16.len() / AEC_FRAME_SAMPLES) * AEC_FRAME_SAMPLES;
        if usable == 0 {
            return;
        }
        let _ = self
            .apm
            .process_reverse_stream(&mut frames_i16[..usable], AEC_SAMPLE_RATE, AEC_CHANNELS);
    }

    pub fn process_capture_frame(&mut self, frame_i16: &mut [i16]) {
        if frame_i16.len() != AEC_FRAME_SAMPLES {
            return;
        }
        let _ = self.apm.set_stream_delay_ms(DEFAULT_STREAM_DELAY_MS);
        let _ = self
            .apm
            .process_stream(frame_i16, AEC_SAMPLE_RATE, AEC_CHANNELS);
    }

    /// Pace reverse-stream frames 1-for-1 (up to 2 gentle catch-up frames) per 10 ms capture frame
    /// so AEC3's internal RenderDelayBuffer stays tightly aligned without bursty jitter.
    fn pace_render_for_one_capture_frame(&mut self) {
        let ring = render_ring();
        if ring.available() > MAX_FRESH_RENDER_SAMPLES {
            ring.trim_to(TRIM_TARGET_RENDER_SAMPLES);
        }
        let max_frames = if ring.available() >= AEC_FRAME_SAMPLES * 4 {
            2
        } else {
            1
        };
        let mut rframe = [0i16; AEC_FRAME_SAMPLES];
        for _ in 0..max_frames {
            if ring.pop_frame(&mut rframe) {
                self.feed_render_frames(&mut rframe);
            } else {
                break;
            }
        }
    }

    fn process_block_48k(&mut self, samples: &mut [f32], enabled: bool) {
        if !enabled || samples.is_empty() || is_hardware_aec_active() {
            render_ring().drain_all();
            self.cap_in.clear();
            self.cap_out.clear();
            self.erle_db_smooth *= 0.85;
            self.silent_render_frames = 0;
            AEC_ERLE_DB_BITS.store(self.erle_db_smooth.to_bits(), Ordering::Relaxed);
            return;
        }
        // When speaker output has been completely silent for >1.5s, no acoustic echo can exist;
        // bypass WebRTC AEC3 processing until far-end render energy resumes.
        let far_rms_now = current_render_rms();
        let ring_avail = render_ring().available();
        if far_rms_now < 0.0005 && ring_avail == 0 {
            self.silent_render_frames = self.silent_render_frames.saturating_add(1);
            if self.silent_render_frames >= 150 {
                self.cap_in.clear();
                self.cap_out.clear();
                self.erle_db_smooth *= 0.85;
                AEC_ERLE_DB_BITS.store(self.erle_db_smooth.to_bits(), Ordering::Relaxed);
                return;
            }
        } else {
            self.silent_render_frames = 0;
        }
        for &s in samples.iter() {
            self.cap_in.push_back(f32_to_i16(s));
        }
        let mut frame = [0i16; AEC_FRAME_SAMPLES];
        while self.cap_in.len() >= AEC_FRAME_SAMPLES {
            self.pace_render_for_one_capture_frame();
            let mut in_sq = 0.0f64;
            for slot in &mut frame {
                let v = self.cap_in.pop_front().unwrap_or(0);
                *slot = v;
                in_sq += (v as f64) * (v as f64);
            }
            self.process_capture_frame(&mut frame);
            let mut out_sq = 0.0f64;
            for &o in &frame {
                out_sq += (o as f64) * (o as f64);
                self.cap_out.push_back(i16_to_f32(o));
            }
            // Track live ERLE (dB attenuated) whenever speaker audio is active and mic sees signal
            let in_rms = (in_sq / AEC_FRAME_SAMPLES as f64).sqrt() as f32;
            let out_rms = (out_sq / AEC_FRAME_SAMPLES as f64).sqrt() as f32;
            let far_rms = current_render_rms();
            if far_rms > 0.004 && in_rms > 40.0 {
                let inst_db = (20.0 * (in_rms / out_rms.max(1.0)).log10()).clamp(0.0, 45.0);
                self.erle_db_smooth = self.erle_db_smooth * 0.72 + inst_db * 0.28;
            } else {
                self.erle_db_smooth *= 0.90;
            }
            AEC_ERLE_DB_BITS.store(self.erle_db_smooth.to_bits(), Ordering::Relaxed);
        }
        for s in samples.iter_mut() {
            *s = self.cap_out.pop_front().unwrap_or(0.0);
        }
    }
}

/// Run WebRTC AEC3 on a 48 kHz mono capture block in-place.
/// Always drains the far-end render queue when disabled or when macOS hardware AEC is active.
pub fn process_capture_48k_mono(samples: &mut [f32], enabled: bool) {
    let engine = CAPTURE_AEC.get_or_init(|| Mutex::new(AecEngine::new()));
    if let Ok(mut g) = engine.lock() {
        g.process_block_48k(samples, enabled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_delay_scenario(delay_ms: usize) -> f64 {
        let mut engine = AecEngine::new();
        let total_frames = 300; // 3.0s @ 10ms/frame
        let delay_samples = delay_ms * 48;
        let mut far = vec![0i16; total_frames * AEC_FRAME_SAMPLES];
        let mut lcg: u32 = 0x1234_5678;
        let mut lp = 0.0f32;
        for (i, slot) in far.iter_mut().enumerate() {
            lcg = lcg.wrapping_mul(1664525).wrapping_add(1013904223);
            let white = ((lcg >> 16) as i16) as f32 / 32768.0;
            lp = lp * 0.72 + white * 0.28;
            let t = i as f32 / 48_000.0;
            let env = 0.35 + 0.65 * (2.0 * std::f32::consts::PI * 3.2 * t).sin().abs();
            *slot = f32_to_i16(lp * env * 1.6);
        }

        let mut in_sq_tail = 0.0f64;
        let mut out_sq_tail = 0.0f64;
        for f in 0..total_frames {
            let base = f * AEC_FRAME_SAMPLES;
            let mut render_frame = [0i16; AEC_FRAME_SAMPLES];
            render_frame.copy_from_slice(&far[base..base + AEC_FRAME_SAMPLES]);
            engine.feed_render_frames(&mut render_frame);

            let mut near_in = [0i16; AEC_FRAME_SAMPLES];
            for i in 0..AEC_FRAME_SAMPLES {
                let gidx = base + i;
                if gidx >= delay_samples {
                    near_in[i] = ((far[gidx - delay_samples] as f32) * 0.65) as i16;
                }
            }
            let mut near_out = near_in;
            engine.process_capture_frame(&mut near_out);

            if f >= total_frames - 50 {
                for i in 0..AEC_FRAME_SAMPLES {
                    let a = near_in[i] as f64;
                    let b = near_out[i] as f64;
                    in_sq_tail += a * a;
                    out_sq_tail += b * b;
                }
            }
        }
        let in_rms = (in_sq_tail / (50 * AEC_FRAME_SAMPLES) as f64).sqrt();
        let out_rms = (out_sq_tail / (50 * AEC_FRAME_SAMPLES) as f64).sqrt();
        20.0 * (in_rms / out_rms.max(1.0)).log10()
    }

    #[test]
    fn webrtc_aec3_attenuates_delayed_speaker_echo() {
        for delay_ms in [20usize, 60, 120] {
            let reduction_db = run_delay_scenario(delay_ms);
            assert!(
                reduction_db > 15.0,
                "expected WebRTC AEC3 to attenuate {delay_ms}ms delayed speaker echo by >15 dB, got {reduction_db:.1} dB"
            );
        }
    }
}
