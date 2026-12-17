//! Native Voice Engine (`cpal` microphone capture + live DSP/gate + `cpal` loopback & test tone),
//! Live Soundhouse WebSocket client (`ws://127.0.0.1:20650/soundhouse`),
//! Persistent Voice Settings (`~/.config/tawks/forma_voice_settings.json`),
//! and live GPU `Canvas` Video/Screen-Share surface for `LobbyPane.forma`.

use crate::dpdfnet::{self, DpdfNetEngine};
use crate::stack;
use crate::voiceprint::{self, VoiceprintEngine, VOICEPRINT_WINDOW_SAMPLES_16K};
use arc_swap::ArcSwap;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use forma_core::{
    el_canvas, el_col, update_canvas_rgba, with_ui, Corners, NodeId, Overflow, StylePatch,
    StyleRule, StyleSheet,
};
use rubato::{Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

fn default_dpdfnet_model() -> String {
    dpdfnet::DEFAULT_DPDFNET_MODEL.to_string()
}

fn default_true() -> bool {
    true
}

fn default_voice_bitrate_kbps() -> u32 {
    96
}

fn default_voiceprint_strictness() -> f32 {
    0.34
}

/// Per-microphone calibration profile learned from a 10-second guided room + voice sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MicCalibrationProfile {
    /// Ambient room/TV noise floor (dBFS, p75 of quiet phase)
    pub room_floor_db: f32,
    /// Peak ambient room/TV level observed during quiet phase (dBFS, p95)
    pub room_peak_db: f32,
    /// 16-band quiet room spectral fingerprint (0.0..1.0)
    pub room_bands: [f32; 16],
    /// Soft / median / loud close-mic speaking levels (dBFS)
    pub speech_soft_db: f32,
    pub speech_median_db: f32,
    pub speech_loud_db: f32,
    /// Learned vocal fundamental frequency range (Hz)
    pub f0_min_hz: f32,
    pub f0_max_hz: f32,
    /// Measured DPDFNet2 pass-through attenuation on this mic + voice (dB)
    pub dpdfnet_offset_db: f32,
    /// Recommended gate threshold derived from room_peak_db and speech_soft_db
    pub recommended_threshold_db: f32,
    /// Unix timestamp (secs) when calibrated
    pub calibrated_at: u64,
}

impl Default for MicCalibrationProfile {
    fn default() -> Self {
        Self {
            room_floor_db: -64.0,
            room_peak_db: -54.0,
            room_bands: [0.0; 16],
            speech_soft_db: -36.0,
            speech_median_db: -26.0,
            speech_loud_db: -18.0,
            f0_min_hz: 95.0,
            f0_max_hz: 260.0,
            dpdfnet_offset_db: 7.5,
            recommended_threshold_db: -42.0,
            calibrated_at: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceSettings {
    pub input_device: String,
    pub output_device: String,
    pub input_volume: f32,
    pub output_volume: f32,
    /// `"vad"` (Voice activity) or `"ptt"` (Push to talk)
    pub capture_mode: String,
    /// Key binding for push to talk (e.g. `"t"`, `"space"`, `"mouse4"`)
    pub capture_binding: String,
    pub auto_sensitivity: bool,
    /// Manual voice activity threshold in dBFS (`-80.0..=0.0`)
    pub threshold_db: f32,
    /// Milliseconds the mic stays open after releasing push-to-talk (`0..=1000`)
    pub ptt_release_delay_ms: f32,
    pub ptt_sounds: bool,
    /// `"off" | "standard" | "enhanced" | "maximum"`
    pub noise_suppression: String,
    /// Selected DPDFNet model ID (`dpdfnet2_48khz_hr`, `dpdfnet8_48khz_hr`, `dpdfnet2`, `baseline`)
    #[serde(default = "default_dpdfnet_model")]
    pub dpdfnet_model: String,
    pub echo_cancellation: bool,
    pub auto_gain_control: bool,
    /// Lower Lobby TV and screen-share audio while friends are speaking
    #[serde(default = "default_true")]
    pub auto_ducking: bool,
    /// Opus voice publish bitrate in kbps (`64`, `96`, `128`) with RED + DTX
    #[serde(default = "default_voice_bitrate_kbps")]
    pub voice_bitrate_kbps: u32,
    /// `"720p30" | "1080p60" | "source"`
    pub screen_quality: String,
    /// Per-microphone learned calibration profiles (keyed by device name)
    #[serde(default)]
    pub mic_profiles: HashMap<String, MicCalibrationProfile>,
    /// When enabled with an enrolled voiceprint, rejects other speakers (TV announcers, roommates)
    #[serde(default)]
    pub voiceprint_enabled: bool,
    /// Cosine similarity threshold (`0.26` Relaxed, `0.34` Balanced, `0.46` Strict)
    #[serde(default = "default_voiceprint_strictness")]
    pub voiceprint_strictness: f32,
    /// 512-dim L2-normalized WeSpeaker CAM++ centroid for the local user
    #[serde(default)]
    pub voiceprint_embedding: Vec<f32>,
    /// Number of 1s speech windows averaged to build `voiceprint_embedding`
    #[serde(default)]
    pub voiceprint_samples: usize,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            input_device: "Default".into(),
            output_device: "Default".into(),
            input_volume: 100.0,
            output_volume: 80.0,
            capture_mode: "vad".into(),
            capture_binding: "t".into(),
            auto_sensitivity: true,
            threshold_db: -40.0,
            ptt_release_delay_ms: 200.0,
            ptt_sounds: false,
            noise_suppression: "enhanced".into(),
            dpdfnet_model: default_dpdfnet_model(),
            echo_cancellation: true,
            auto_gain_control: true,
            auto_ducking: true,
            voice_bitrate_kbps: default_voice_bitrate_kbps(),
            screen_quality: "1080p60".into(),
            mic_profiles: HashMap::new(),
            voiceprint_enabled: false,
            voiceprint_strictness: default_voiceprint_strictness(),
            voiceprint_embedding: Vec::new(),
            voiceprint_samples: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DenoiserRuntimeStatus {
    pub active_engine: String,
    pub fallback_reason: Option<String>,
    pub avg_frame_ms: f32,
}

impl Default for DenoiserRuntimeStatus {
    fn default() -> Self {
        Self {
            active_engine: "RNNoise (Enhanced)".into(),
            fallback_reason: None,
            avg_frame_ms: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GateStatus {
    pub level_db: f32,
    pub threshold_db: f32,
    pub noise_floor_db: f32,
    pub clipping: bool,
    pub open: bool,
    pub error: Option<String>,
}

impl Default for GateStatus {
    fn default() -> Self {
        Self {
            level_db: -120.0,
            threshold_db: -40.0,
            noise_floor_db: -58.0,
            clipping: false,
            open: false,
            error: None,
        }
    }
}

/// Real-time background room audio classification computed from pre-NS ambient dynamics,
/// neural denoiser attenuation, musical-tone discrimination, and rejected VAD activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BackgroundNoiseKind {
    #[default]
    None,
    Ambient,
    Music,
    TvMedia,
    Breath,
    Bark,
}

impl BackgroundNoiseKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Quiet",
            Self::Ambient => "Room noise",
            Self::Music => "Music",
            Self::TvMedia => "TV / media",
            Self::Breath => "Breath / wind",
            Self::Bark => "Dog bark",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct VoicedFrameAnalysis {
    pitch_corr: f32,
    best_lag: usize,
    zcr: f32,
    crest: f32,
    low_ratio: f32,
    top2_ratio: f32,
    is_breath: bool,
    is_bark: bool,
}

/// Real-time mono audio DSP processor:
/// input volume gain, DC/rumble high-pass, WebRTC AEC3 echo cancellation,
/// DPDFNet ONNX neural speech enhancement (in `"maximum"` mode, paired with `nnnoiseless`
/// neural speech-probability VAD) or Xiph RNNoise (`"enhanced"`), AGC envelope, and hard-zero VAD gate.
pub struct DspProcessor {
    hp_prev_in: f32,
    hp_prev_out: f32,
    hp_b1_in: f32,
    hp_b2_in: f32,
    hp_b1_out: f32,
    hp_b2_out: f32,
    pre_ns_db_hist: [f32; 5],
    aligned_supp_smooth: f32,
    raw_corr_smooth: f32,
    tv_present: bool,
    noise_floor_db: f32,
    floor_initialized: bool,
    ambient_raw_db: f32,
    ambient_peak_db: f32,
    ambient_var_db: f32,
    ambient_initialized: bool,
    bg_vad_activity: f32,
    bg_music_activity: f32,
    bg_ns_activity: f32,
    bg_kind: BackgroundNoiseKind,
    last_frame_musical: bool,
    last_frame_breath: bool,
    last_frame_bark: bool,
    prev_pitch_lag: usize,
    prev2_pitch_lag: usize,
    pitch_lock_frames: u8,
    breath_streak: u8,
    breath_hold_frames: u8,
    bark_hold_frames: u8,
    prev_pre_ns_db: f32,
    impulse_shock_frames: u8,
    agc_gain: f32,
    gate_gain: f32,
    speech_frames: u8,
    hold_samples_left: usize,
    sample_rate: f32,
    rnnoise: Box<nnnoiseless::DenoiseState<'static>>,
    dpdfnet: Option<DpdfNetEngine>,
    dpdfnet_loaded_id: String,
    dpdfnet_last_gen: u64,
    dpdfnet_fallback_reason: Option<String>,
    dpdfnet_overbudget_streak: u8,
    dpdfnet_avg_ms: f32,
    /// Hangover frames (10ms each) keeping DPDFNet active during & after speech/signal,
    /// so prolonged silence while watching TV skips ONNX inference without ever cutting speech onset.
    dpdfnet_active_hold: u16,
    /// Consecutive frames DPDFNet has been running since waking from idle (used for smooth
    /// RNNoise -> DPDFNet warmup handoff so STFT/RNN cold-start latency never drops word onsets).
    dpdfnet_active_streak: u16,
    rn_in: Vec<f32>,
    rn_out: VecDeque<f32>,
    lookahead_buf: VecDeque<f32>,
    comp_env: f32,
    clip_hold_samples: usize,
    pitch_win: VecDeque<f32>,
    raw_pitch_win: VecDeque<f32>,
    last_vad_prob: f32,
    last_voiced_score: f32,
    ns_reduction_db_smooth: f32,
    raw_bands_smooth: [f32; 16],
    clean_bands_smooth: [f32; 16],
    peak_bands_hold: [f32; 16],
    pre_dsp_buf: Vec<f32>,
    /// Post-HPF 48 kHz snapshot used for calibration & 16 kHz speaker voiceprint decimation.
    post_hpf_buf: Vec<f32>,
    /// Decimation scratch buffer (48 kHz -> 16 kHz) for voiceprint & calibration.
    vp_decim_tmp: Vec<f32>,
    /// Rolling 1.015s (16,240-sample) 16 kHz ring buffer for background speaker verification.
    vp_16k_ring: VecDeque<f32>,
    /// Frames elapsed since the last background voiceprint inference submission.
    vp_frames_since_submit: u16,
    /// Most recent detected vocal fundamental frequency (Hz) when voiced.
    last_f0_hz: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ScopeSample {
    /// Raw incoming mic level before AEC/NS/gate (0.0..1.0 normalized dB scale).
    pub raw_level: f32,
    /// Cleaned outgoing voice level after AEC + NS + Gate + Limiter (0.0..1.0).
    pub clean_level: f32,
    /// Far-end speaker reference level (0.0..1.0).
    pub speaker_level: f32,
    /// Whether the voice gate is currently passing speech.
    pub gate_open: bool,
}

#[derive(Clone, Debug)]
pub struct VoiceScopeSnapshot {
    pub samples: Vec<ScopeSample>,
    pub raw_bands: [f32; 16],
    pub clean_bands: [f32; 16],
    pub peak_bands: [f32; 16],
    pub threshold_norm: f32,
    pub raw_db: f32,
    pub clean_db: f32,
    pub speaker_db: f32,
    pub ns_reduction_db: f32,
    pub aec_erle_db: f32,
    pub hardware_aec: bool,
    pub aec_enabled: bool,
    pub ns_label: String,
    pub vad_prob: f32,
    pub agc_gain_db: f32,
    pub gate_open: bool,
    pub clipping: bool,
    pub bg_noise_kind: BackgroundNoiseKind,
    pub ambient_db: f32,
    pub voiceprint_active: bool,
    pub voiceprint_sim: f32,
    pub voiceprint_matched: bool,
    pub voiceprint_blocked: bool,
    pub calibrated: bool,
}

impl Default for VoiceScopeSnapshot {
    fn default() -> Self {
        Self {
            samples: vec![ScopeSample::default(); 120],
            raw_bands: [0.0; 16],
            clean_bands: [0.0; 16],
            peak_bands: [0.0; 16],
            threshold_norm: 0.5,
            raw_db: -80.0,
            clean_db: -80.0,
            speaker_db: -80.0,
            ns_reduction_db: 0.0,
            aec_erle_db: 0.0,
            hardware_aec: false,
            aec_enabled: true,
            ns_label: "Off".into(),
            vad_prob: 0.0,
            agc_gain_db: 0.0,
            gate_open: false,
            clipping: false,
            bg_noise_kind: BackgroundNoiseKind::None,
            ambient_db: -80.0,
            voiceprint_active: false,
            voiceprint_sim: -1.0,
            voiceprint_matched: false,
            voiceprint_blocked: false,
            calibrated: false,
        }
    }
}

/// 16 logarithmic frequency centers (80 Hz → 8.8 kHz) for the live pre/post Voice Spectrum analyzer.
const SPECTRUM_FREQS_HZ: [f32; 16] = [
    80.0, 115.0, 160.0, 225.0, 315.0, 440.0, 620.0, 860.0,
    1200.0, 1700.0, 2400.0, 3300.0, 4600.0, 6200.0, 7400.0, 8800.0,
];

/// Fast Goertzel 16-band spectrum magnitude (0.0..1.0 normalized dB) on a 48 kHz frame.
/// Runs with stride 2 (effective 24 kHz Nyquist = 12 kHz, cleanly covering all 16 bands up to 8.8 kHz).
fn compute_spectrum_16(samples: &[f32], sample_rate: f32, scale: f32) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    let stride = if sample_rate >= 40_000.0 { 2usize } else { 1usize };
    let n = (samples.len() / stride).min(240);
    if n < 16 {
        return out;
    }
    let eff_sr = sample_rate / stride as f32;
    let inv_n = 2.0 / n as f32;
    for (bi, &freq) in SPECTRUM_FREQS_HZ.iter().enumerate() {
        let omega = 2.0 * std::f32::consts::PI * (freq / eff_sr);
        let coeff = 2.0 * omega.cos();
        let mut s1 = 0.0f32;
        let mut s2 = 0.0f32;
        for i in 0..n {
            // Simple Hann taper prevents spectral leakage between adjacent bars
            let t = i as f32 / (n - 1) as f32;
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * t).cos();
            let x = samples[i * stride] * scale * w;
            let s0 = x + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let power = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
        let mag = power.sqrt() * inv_n * 2.2;
        let db = if mag > 1e-6 {
            (20.0 * mag.log10()).clamp(-76.0, 0.0)
        } else {
            -76.0
        };
        out[bi] = ((db + 72.0) / 68.0).clamp(0.0, 1.0);
    }
    out
}

const SCOPE_HISTORY_LEN: usize = 120;
static VOICE_SCOPE: OnceLock<Mutex<VoiceScopeSnapshot>> = OnceLock::new();

#[inline]
fn rms_to_db(rms: f32) -> f32 {
    if rms > 1e-6 {
        (20.0 * rms.log10()).clamp(-80.0, 0.0)
    } else {
        -80.0
    }
}

#[inline]
fn db_to_scope_norm(db: f32) -> f32 {
    ((db + 74.0) / 70.0).clamp(0.0, 1.0)
}

pub fn current_scope_snapshot() -> VoiceScopeSnapshot {
    VOICE_SCOPE
        .get_or_init(|| Mutex::new(VoiceScopeSnapshot::default()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

/// Renders a crisp 2x HiDPI dual-layer real-time Voice Processing Scope (`1120x208` RGBA for `560x104` logical):
/// - Deep studio backdrop with subtle dB grid & dashed gate threshold line
/// - Cyan bottom trace: Far-end Speaker Reference (friends, Lobby TV, Hear-yourself)
/// - Rose/coral translucent area + shaded "stripped" delta: Raw incoming mic signal (echo/keyboard/fan)
/// - Vibrant Tawks neon green glowing trace + playhead pulse: Cleaned outgoing voice after AEC + NS + Gate
pub fn render_voice_scope_rgba(snap: &VoiceScopeSnapshot, w: u32, h: u32) -> Vec<u8> {
    let wi = w.max(4) as usize;
    let hi = h.max(4) as usize;
    let wf = wi as f32;
    let hf = hi as f32;
    let mut px = vec![0u8; wi * hi * 4];

    // 1. Deep studio dark gradient backdrop
    for y in 0..hi {
        let ny = y as f32 / hf;
        let br = (11.0 + ny * 6.0) as u8;
        let bg = (12.0 + ny * 7.0) as u8;
        let bb = (17.0 + ny * 10.0) as u8;
        let row = y * wi * 4;
        for x in 0..wi {
            let o = row + x * 4;
            px[o] = br;
            px[o + 1] = bg;
            px[o + 2] = bb;
            px[o + 3] = 255;
        }
    }

    let blend = |buf: &mut [u8], x: usize, y: usize, r: f32, g: f32, b: f32, a: f32| {
        if x >= wi || y >= hi || a <= 0.001 {
            return;
        }
        let a = a.clamp(0.0, 1.0);
        let o = (y * wi + x) * 4;
        buf[o] = (buf[o] as f32 * (1.0 - a) + r * a).clamp(0.0, 255.0) as u8;
        buf[o + 1] = (buf[o + 1] as f32 * (1.0 - a) + g * a).clamp(0.0, 255.0) as u8;
        buf[o + 2] = (buf[o + 2] as f32 * (1.0 - a) + b * a).clamp(0.0, 255.0) as u8;
        buf[o + 3] = 255;
    };

    let pad_t = (hf * 0.08).max(4.0);
    let pad_b = (hf * 0.10).max(6.0);
    let usable_h = (hf - pad_t - pad_b).max(10.0);
    let base_y = hf - pad_b;
    let level_to_y = |lvl: f32| -> f32 { base_y - lvl.clamp(0.0, 1.0) * usable_h };

    // 2. Subtle studio dB gridlines (-60, -40, -20 dB) + vertical time markers
    for &grid_db in &[-60.0f32, -40.0, -20.0] {
        let gy = level_to_y(db_to_scope_norm(grid_db)).round() as usize;
        if gy < hi {
            for x in 0..wi {
                blend(&mut px, x, gy, 255.0, 255.0, 255.0, 0.055);
            }
        }
    }
    for seg in 1..6usize {
        let gx = (wi * seg) / 6;
        for y in (pad_t as usize)..(base_y as usize).min(hi) {
            if (y / 4) % 2 == 0 {
                blend(&mut px, gx, y, 255.0, 255.0, 255.0, 0.045);
            }
        }
    }

    // 3. Interpolated sample arrays across every pixel column x in 0..plot_w
    let plot_w = wi.saturating_sub((wf * 0.018) as usize).max(4);
    let n = snap.samples.len();
    let sample_at = |x: usize| -> (f32, f32, f32, bool) {
        if n == 0 {
            return (0.0, 0.0, 0.0, false);
        }
        if n == 1 {
            let s = snap.samples[0];
            return (s.raw_level, s.clean_level, s.speaker_level, s.gate_open);
        }
        let pos = (x as f32 / (plot_w - 1).max(1) as f32) * (n - 1) as f32;
        let i0 = (pos.floor() as usize).min(n - 1);
        let i1 = (i0 + 1).min(n - 1);
        let f = pos - i0 as f32;
        let a = snap.samples[i0];
        let b = snap.samples[i1];
        (
            a.raw_level + (b.raw_level - a.raw_level) * f,
            a.clean_level + (b.clean_level - a.clean_level) * f,
            a.speaker_level + (b.speaker_level - a.speaker_level) * f,
            b.gate_open,
        )
    };

    let mut raw_ys = vec![base_y; plot_w];
    let mut clean_ys = vec![base_y; plot_w];
    let mut spk_ys = vec![base_y; plot_w];

    for x in 0..plot_w {
        let (raw_l, clean_l, spk_l, gate_open) = sample_at(x);
        let ry = level_to_y(raw_l);
        let cy = level_to_y(clean_l);
        let sy = level_to_y(spk_l * 0.85);
        raw_ys[x] = ry;
        clean_ys[x] = cy;
        spk_ys[x] = sy;

        // Subtle cyan Speaker Reference fill (shows far-end speaker audio being cancelled!)
        if spk_l > 0.025 {
            let y0 = sy.floor().max(pad_t) as usize;
            let y1 = (base_y as usize).min(hi);
            for y in y0..y1 {
                let t = ((y as f32 - sy) / (base_y - sy).max(1.0)).clamp(0.0, 1.0);
                let alpha = (0.24 * (1.0 - t * 0.72)).max(0.03);
                blend(&mut px, x, y, 56.0, 189.0, 248.0, alpha);
            }
        }

        // Rose/coral "Stripped Noise / Echo" delta zone between Raw Mic (ry) and Cleaned Out (cy)!
        if raw_l > clean_l + 0.018 {
            let y0 = ry.floor().max(pad_t) as usize;
            let y1 = cy.ceil().min(base_y).min(hf) as usize;
            for y in y0..y1 {
                let t = ((y as f32 - ry) / (cy - ry).max(1.0)).clamp(0.0, 1.0);
                // Crisp subtle diagonal hatch highlights removed noise energy
                let hatch = if ((x + y) / 6) % 2 == 0 { 1.18 } else { 0.86 };
                let alpha = (0.30 * (1.0 - t * 0.45) * hatch).clamp(0.06, 0.42);
                blend(&mut px, x, y, 244.0, 63.0, 94.0, alpha);
            }
        }

        // Vibrant Tawks Neon Green Cleaned Voice fill
        if clean_l > 0.012 {
            let y0 = cy.floor().max(pad_t) as usize;
            let y1 = (base_y as usize).min(hi);
            for y in y0..y1 {
                let t = ((y as f32 - cy) / (base_y - cy).max(1.0)).clamp(0.0, 1.0);
                let top_alpha = if gate_open { 0.44 } else { 0.18 };
                let alpha = top_alpha * (1.0 - t * 0.82);
                blend(&mut px, x, y, 57.0, 255.0, 20.0, alpha);
            }
        }
    }

    // Helper: anti-aliased 2px-thick polyline stroke with subtle halo
    let stroke_curve = |buf: &mut [u8], ys: &[f32], r: f32, g: f32, b: f32, alpha: f32, thick: f32| {
        for x in 0..ys.len() {
            let y_cur = ys[x];
            let y_prev = if x > 0 { ys[x - 1] } else { y_cur };
            let ymin = y_cur.min(y_prev);
            let ymax = y_cur.max(y_prev);
            let iy0 = ((ymin - thick - 1.5).floor() as i32).max(0) as usize;
            let iy1 = ((ymax + thick + 1.5).ceil() as i32).min(hi as i32 - 1) as usize;
            for y in iy0..=iy1 {
                let yf = y as f32 + 0.5;
                let dist = if yf < ymin {
                    ymin - yf
                } else if yf > ymax {
                    yf - ymax
                } else {
                    0.0
                };
                if dist <= thick + 1.2 {
                    let cov = ((thick + 0.6 - dist) / 1.2).clamp(0.0, 1.0);
                    blend(buf, x, y, r, g, b, alpha * cov);
                }
            }
        }
    };

    // 4. Dashed Gate Threshold Line
    let thresh_y = level_to_y(snap.threshold_norm).round() as usize;
    if thresh_y > 1 && thresh_y + 1 < hi {
        let (tr, tg, tb, ta) = if snap.gate_open {
            (57.0, 255.0, 20.0, 0.42)
        } else {
            (212.0, 212.0, 216.0, 0.24)
        };
        for x in 0..plot_w {
            if (x / 10) % 2 == 0 {
                blend(&mut px, x, thresh_y, tr, tg, tb, ta);
                blend(&mut px, x, thresh_y + 1, tr, tg, tb, ta * 0.5);
            }
        }
    }

    // 5. Crisp anti-aliased strokes: Cyan Speaker Ref -> Rose Raw Mic -> Neon Green Cleaned Voice
    stroke_curve(&mut px, &spk_ys, 56.0, 189.0, 248.0, 0.72, 1.4);
    stroke_curve(&mut px, &raw_ys, 251.0, 113.0, 133.0, 0.85, 1.6);
    // Soft green glow behind cleaned voice trace + sharp bright core
    stroke_curve(&mut px, &clean_ys, 57.0, 255.0, 20.0, 0.28, 3.6);
    stroke_curve(&mut px, &clean_ys, 128.0, 255.0, 102.0, 0.96, 1.8);

    // 6. Live glowing playhead dot at right edge (current cleaned voice output!)
    let head_x = (plot_w - 1) as f32;
    let head_y = clean_ys[plot_w - 1];
    let dot_r = if snap.gate_open { 6.5f32 } else { 4.2f32 };
    let x0 = ((head_x - dot_r - 3.0).floor() as i32).max(0) as usize;
    let x1 = ((head_x + dot_r + 3.0).ceil() as i32).min(wi as i32 - 1) as usize;
    let y0 = ((head_y - dot_r - 3.0).floor() as i32).max(0) as usize;
    let y1 = ((head_y + dot_r + 3.0).ceil() as i32).min(hi as i32 - 1) as usize;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 - head_x).hypot(y as f32 - head_y)).max(0.0);
            if d < dot_r + 3.0 {
                let halo = ((dot_r + 3.0 - d) / (dot_r + 3.0)).powi(2) * 0.55;
                blend(&mut px, x, y, 57.0, 255.0, 20.0, halo);
            }
            if d < dot_r * 0.55 {
                let core = ((dot_r * 0.55 - d) / 1.5).clamp(0.0, 1.0);
                blend(&mut px, x, y, 240.0, 255.0, 235.0, core);
            }
        }
    }

    px
}

/// Renders a crisp 2x HiDPI 16-band dual-layer Voice Spectrum Analyzer (`1120x208` RGBA):
/// - Coral/rose translucent ghost bars show raw incoming noise/rumble/keyboard energy per band
/// - Vibrant Tawks neon green rounded bars + glowing peak-hold caps show cleaned outgoing voice
/// - Subtle emerald highlight spans the human vocal formant region (300 Hz–3.4 kHz)
pub fn render_voice_spectrum_rgba(snap: &VoiceScopeSnapshot, w: u32, h: u32) -> Vec<u8> {
    let wi = w.max(4) as usize;
    let hi = h.max(4) as usize;
    let wf = wi as f32;
    let hf = hi as f32;
    let mut px = vec![0u8; wi * hi * 4];

    for y in 0..hi {
        let ny = y as f32 / hf;
        let br = (11.0 + ny * 6.0) as u8;
        let bg = (12.0 + ny * 7.0) as u8;
        let bb = (17.0 + ny * 10.0) as u8;
        let row = y * wi * 4;
        for x in 0..wi {
            let o = row + x * 4;
            px[o] = br;
            px[o + 1] = bg;
            px[o + 2] = bb;
            px[o + 3] = 255;
        }
    }

    let blend = |buf: &mut [u8], x: usize, y: usize, r: f32, g: f32, b: f32, a: f32| {
        if x >= wi || y >= hi || a <= 0.001 {
            return;
        }
        let a = a.clamp(0.0, 1.0);
        let o = (y * wi + x) * 4;
        buf[o] = (buf[o] as f32 * (1.0 - a) + r * a).clamp(0.0, 255.0) as u8;
        buf[o + 1] = (buf[o + 1] as f32 * (1.0 - a) + g * a).clamp(0.0, 255.0) as u8;
        buf[o + 2] = (buf[o + 2] as f32 * (1.0 - a) + b * a).clamp(0.0, 255.0) as u8;
        buf[o + 3] = 255;
    };

    let pad_x = (wf * 0.03).max(8.0);
    let pad_t = (hf * 0.10).max(6.0);
    let pad_b = (hf * 0.14).max(10.0);
    let usable_w = (wf - pad_x * 2.0).max(16.0);
    let usable_h = (hf - pad_t - pad_b).max(12.0);
    let base_y = hf - pad_b;

    // Subtle human vocal formant band highlight (bars 4..12 = 315 Hz–3.3 kHz)
    let slot_w = usable_w / 16.0;
    let vx0 = (pad_x + slot_w * 4.0) as usize;
    let vx1 = ((pad_x + slot_w * 12.0) as usize).min(wi);
    for y in (pad_t as usize)..(base_y as usize).min(hi) {
        for x in vx0..vx1 {
            blend(&mut px, x, y, 57.0, 255.0, 20.0, 0.025);
        }
    }

    // Horizontal studio gridlines
    for seg in 1..4usize {
        let gy = (pad_t + usable_h * (seg as f32 / 4.0)).round() as usize;
        for x in 0..wi {
            blend(&mut px, x, gy, 255.0, 255.0, 255.0, 0.05);
        }
    }

    // Baseline
    let by = (base_y as usize).min(hi - 1);
    for x in (pad_x as usize)..((wf - pad_x) as usize).min(wi) {
        blend(&mut px, x, by, 255.0, 255.0, 255.0, 0.10);
    }

    let gap = (slot_w * 0.24).clamp(4.0, 16.0);
    let bar_w = (slot_w - gap).max(6.0);
    let corner_r = (bar_w * 0.22).clamp(3.0, 9.0);

    let fill_rounded_bar = |buf: &mut [u8],
                            x0: f32,
                            y0: f32,
                            bw: f32,
                            y1: f32,
                            top_rgb: (f32, f32, f32),
                            bot_rgb: (f32, f32, f32),
                            alpha: f32,
                            hatched: bool| {
        if y1 <= y0 + 1.0 {
            return;
        }
        let ix0 = (x0.floor() as i32).max(0) as usize;
        let ix1 = ((x0 + bw).ceil() as i32).min(wi as i32) as usize;
        let iy0 = (y0.floor() as i32).max(0) as usize;
        let iy1 = (y1.ceil() as i32).min(hi as i32) as usize;
        let rr = corner_r.min((y1 - y0) * 0.45).min(bw * 0.48);
        for y in iy0..iy1 {
            let yf = y as f32 + 0.5;
            let t = ((yf - y0) / (y1 - y0).max(1.0)).clamp(0.0, 1.0);
            let r = top_rgb.0 * (1.0 - t) + bot_rgb.0 * t;
            let g = top_rgb.1 * (1.0 - t) + bot_rgb.1 * t;
            let b = top_rgb.2 * (1.0 - t) + bot_rgb.2 * t;
            for x in ix0..ix1 {
                let xf = x as f32 + 0.5;
                // Top-left & top-right rounded cap anti-aliasing
                let mut cov = 1.0f32;
                if yf < y0 + rr {
                    if xf < x0 + rr {
                        let d = (xf - (x0 + rr)).hypot(yf - (y0 + rr));
                        cov = (rr + 0.6 - d).clamp(0.0, 1.0);
                    } else if xf > x0 + bw - rr {
                        let d = (xf - (x0 + bw - rr)).hypot(yf - (y0 + rr));
                        cov = (rr + 0.6 - d).clamp(0.0, 1.0);
                    }
                }
                if cov <= 0.01 {
                    continue;
                }
                let h_mul = if hatched {
                    if ((x + y) / 5) % 2 == 0 { 1.15 } else { 0.72 }
                } else {
                    1.0
                };
                blend(buf, x, y, r, g, b, alpha * cov * h_mul);
            }
        }
    };

    for i in 0..16 {
        let bx = pad_x + i as f32 * slot_w + gap * 0.5;
        let raw_v = snap.raw_bands[i].clamp(0.0, 1.0);
        let clean_v = snap.clean_bands[i].clamp(0.0, 1.0);
        let peak_v = snap.peak_bands[i].clamp(0.0, 1.0);

        // Subtle recessed bar track
        fill_rounded_bar(
            &mut px,
            bx,
            pad_t,
            bar_w,
            base_y,
            (255.0, 255.0, 255.0),
            (255.0, 255.0, 255.0),
            0.032,
            false,
        );

        // Coral/rose raw incoming energy ghost bar (shows stripped rumble / clacks!)
        if raw_v > 0.02 {
            let ry = base_y - raw_v * usable_h;
            let is_stripped = raw_v > clean_v + 0.06;
            fill_rounded_bar(
                &mut px,
                bx,
                ry,
                bar_w,
                base_y,
                (251.0, 113.0, 133.0),
                (225.0, 29.0, 72.0),
                if is_stripped { 0.42 } else { 0.24 },
                is_stripped,
            );
        }

        // Neon green cleaned voice bar
        if clean_v > 0.015 {
            let cy = base_y - clean_v * usable_h;
            let top = if snap.gate_open {
                (134.0, 255.0, 108.0)
            } else {
                (57.0, 220.0, 60.0)
            };
            let bot = if snap.gate_open {
                (22.0, 163.0, 74.0)
            } else {
                (20.0, 83.0, 45.0)
            };
            fill_rounded_bar(
                &mut px,
                bx + 1.5,
                cy,
                (bar_w - 3.0).max(3.0),
                base_y,
                top,
                bot,
                if snap.gate_open { 0.92 } else { 0.45 },
                false,
            );
        }

        // Crisp glowing peak-hold cap
        if peak_v > 0.03 {
            let py = (base_y - peak_v * usable_h).max(pad_t);
            fill_rounded_bar(
                &mut px,
                bx + 1.0,
                py - 3.5,
                (bar_w - 2.0).max(4.0),
                py + 0.5,
                (210.0, 255.0, 195.0),
                (57.0, 255.0, 20.0),
                0.92,
                false,
            );
        }

        // Subtle LED tick under vocal bands vs outer bands
        let tick_y = (base_y + 7.0).min(hf - 4.0) as usize;
        let is_vocal = (4..12).contains(&i);
        let (tr, tg, tb, ta) = if is_vocal {
            (57.0, 255.0, 20.0, 0.35)
        } else {
            (255.0, 255.0, 255.0, 0.14)
        };
        let tx0 = (bx + bar_w * 0.25) as usize;
        let tx1 = ((bx + bar_w * 0.75) as usize).min(wi);
        for x in tx0..tx1 {
            blend(&mut px, x, tick_y, tr, tg, tb, ta);
            blend(&mut px, x, tick_y + 1, tr, tg, tb, ta * 0.6);
        }
    }

    px
}

impl DspProcessor {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            hp_prev_in: 0.0,
            hp_prev_out: 0.0,
            hp_b1_in: 0.0,
            hp_b2_in: 0.0,
            hp_b1_out: 0.0,
            hp_b2_out: 0.0,
            pre_ns_db_hist: [-80.0; 5],
            aligned_supp_smooth: 0.0,
            raw_corr_smooth: 0.0,
            tv_present: false,
            noise_floor_db: -58.0,
            floor_initialized: false,
            ambient_raw_db: -74.0,
            ambient_peak_db: -74.0,
            ambient_var_db: 0.0,
            ambient_initialized: false,
            bg_vad_activity: 0.0,
            bg_music_activity: 0.0,
            bg_ns_activity: 0.0,
            bg_kind: BackgroundNoiseKind::None,
            last_frame_musical: false,
            last_frame_breath: false,
            last_frame_bark: false,
            prev_pitch_lag: 0,
            prev2_pitch_lag: 0,
            pitch_lock_frames: 0,
            breath_streak: 0,
            breath_hold_frames: 0,
            bark_hold_frames: 0,
            prev_pre_ns_db: -80.0,
            impulse_shock_frames: 0,
            agc_gain: 1.0,
            gate_gain: 0.0,
            speech_frames: 0,
            hold_samples_left: 0,
            sample_rate: sample_rate.max(8_000.0),
            rnnoise: nnnoiseless::DenoiseState::new(),
            dpdfnet: None,
            dpdfnet_loaded_id: String::new(),
            dpdfnet_last_gen: 0,
            dpdfnet_fallback_reason: None,
            dpdfnet_overbudget_streak: 0,
            dpdfnet_avg_ms: 0.0,
            dpdfnet_active_hold: 0,
            dpdfnet_active_streak: 0,
            rn_in: Vec::with_capacity(nnnoiseless::DenoiseState::FRAME_SIZE * 2),
            rn_out: VecDeque::with_capacity(nnnoiseless::DenoiseState::FRAME_SIZE * 4),
            lookahead_buf: VecDeque::with_capacity(2048),
            comp_env: 0.0,
            clip_hold_samples: 0,
            pitch_win: VecDeque::with_capacity(1024),
            raw_pitch_win: VecDeque::with_capacity(1024),
            last_vad_prob: 0.0,
            last_voiced_score: 0.0,
            ns_reduction_db_smooth: 0.0,
            raw_bands_smooth: [0.0; 16],
            clean_bands_smooth: [0.0; 16],
            peak_bands_hold: [0.0; 16],
            pre_dsp_buf: Vec::with_capacity(960),
            post_hpf_buf: Vec::with_capacity(960),
            vp_decim_tmp: Vec::with_capacity(320),
            vp_16k_ring: VecDeque::with_capacity(VOICEPRINT_WINDOW_SAMPLES_16K + 320),
            vp_frames_since_submit: 0,
            last_f0_hz: 0.0,
        }
    }

    fn ensure_dpdfnet_loaded(&mut self, model_id: &str) {
        let model_gen = DPDFNET_MODEL_GEN.load(Ordering::Relaxed);
        let desired = dpdfnet::model_info(model_id).id;

        if self.dpdfnet_loaded_id == desired && self.dpdfnet_last_gen == model_gen {
            return;
        }
        self.dpdfnet_loaded_id = desired.to_string();
        self.dpdfnet_last_gen = model_gen;
        self.dpdfnet_overbudget_streak = 0;
        self.dpdfnet_avg_ms = 0.0;
        self.dpdfnet = None;
        self.dpdfnet_fallback_reason = None;

        if cfg!(test) {
            self.dpdfnet_fallback_reason = Some("Test mode (RNNoise fallback)".into());
            return;
        }
        if !dpdfnet::is_model_downloaded(desired) {
            self.dpdfnet_fallback_reason = Some("Model not downloaded — using RNNoise".into());
            return;
        }
        let path = dpdfnet::model_path(desired);
        match DpdfNetEngine::load(desired, &path) {
            Ok(engine) => {
                eprintln!("[audio/dpdfnet] loaded model '{desired}'");
                self.dpdfnet = Some(engine);
                self.dpdfnet_fallback_reason = None;
            }
            Err(err) => {
                eprintln!("[audio/dpdfnet] failed to load '{desired}': {err}; falling back to RNNoise");
                self.dpdfnet = None;
                self.dpdfnet_fallback_reason = Some(format!("Load failed ({err}) — using RNNoise"));
            }
        }
    }

    /// Estimate vocal harmonicity (normalized pitch autocorrelation across 100–400 Hz @ 48 kHz),
    /// zero-crossing rate, crest factor, and whether the frame is a narrowband musical tone
    /// (e.g., piano, flute, guitar sustain) rather than human speech with F2/F3 vocal formants.
    ///
    /// Human speech vowels spread energy across multiple harmonics and broad F1/F2/F3 formants
    /// (`top2_ratio ~ 0.22..0.34`, `pitch_corr ~ 0.45..0.92`), whereas piano notes concentrate
    /// `45%..60%` of total energy into 1–2 narrowband bins (`low_ratio >= 0.72`, `form_ratio <= 0.14`)
    /// or exhibit sine-like sustain (`pitch_corr >= 0.95`, `crest <= 2.15`, `zcr <= 0.025`).
    fn analyze_voiced_48k(win: &VecDeque<f32>, frame: &[f32]) -> VoicedFrameAnalysis {
        if frame.is_empty() {
            return VoicedFrameAnalysis {
                pitch_corr: 0.0,
                zcr: 1.0,
                crest: 10.0,
                ..Default::default()
            };
        }
        // Zero-crossing rate & crest factor on current 10ms frame
        let mut zc = 0usize;
        let mut peak = 0.0f32;
        let mut sum_sq = 0.0f32;
        let mut prev = frame[0];
        for &s in frame {
            if (s >= 0.0) != (prev >= 0.0) {
                zc += 1;
            }
            prev = s;
            let a = s.abs();
            if a > peak {
                peak = a;
            }
            sum_sq += s * s;
        }
        let rms = (sum_sq / frame.len() as f32).sqrt();
        let zcr = zc as f32 / frame.len() as f32;
        let crest = if rms > 1e-6 { peak / rms } else { 10.0 };

        if win.len() < 960 || rms < 1e-4 {
            return VoicedFrameAnalysis {
                pitch_corr: 0.0,
                zcr,
                crest,
                ..Default::default()
            };
        }
        // Copy 960-sample (20ms) window into contiguous slice for fast strided autocorrelation
        let mut buf = [0.0f32; 960];
        let start = win.len() - 960;
        for (i, v) in win.iter().skip(start).take(960).enumerate() {
            buf[i] = *v;
        }
        // Reference half = last 480 samples; search lags 120..=480 (100Hz..400Hz fundamental)
        let mut ref_e = 0.0f32;
        for i in (480..960).step_by(3) {
            ref_e += buf[i] * buf[i];
        }
        if ref_e < 1e-7 {
            return VoicedFrameAnalysis {
                pitch_corr: 0.0,
                zcr,
                crest,
                ..Default::default()
            };
        }
        let mut best_corr = 0.0f32;
        let mut best_lag = 0usize;
        for lag in (120..=480).step_by(4) {
            let mut dot = 0.0f32;
            let mut lag_e = 0.0f32;
            for i in (480..960).step_by(3) {
                let a = buf[i];
                let b = buf[i - lag];
                dot += a * b;
                lag_e += b * b;
            }
            let denom = (ref_e * lag_e).sqrt();
            if denom > 1e-7 {
                let c = dot / denom;
                if c > best_corr {
                    best_corr = c;
                    best_lag = lag;
                }
            }
        }

        // 16-bin log-spaced spectral shape (100 Hz .. 5500 Hz) via Goertzel on stride-2 samples.
        // Precomputed `2 * cos(2*pi*f/24000)` eliminates 3,200 trig calls/sec on the voice DSP thread.
        const MUSIC_BINS_HZ: [f32; 16] = [
            100.0, 130.6, 170.6, 222.8, 291.0, 380.1, 496.5, 648.6,
            847.2, 1106.6, 1445.4, 1888.0, 2466.0, 3221.1, 4207.3, 5500.0,
        ];
        const MUSIC_BINS_COEFF: [f32; 16] = [
            1.999_314_5, 1.998_831_2, 1.998_005_3, 1.996_597_1,
            1.994_195_3, 1.990_103_4, 1.983_134_7, 1.971_274_1,
            1.951_118_8, 1.916_967_5, 1.859_426_3, 1.763_482_1,
            1.606_209_9, 1.356_721_9, 0.985_743_8, 0.483_777_4,
        ];
        let n = frame.len() / 2;
        let mut tot = 0.0f32;
        let mut f0_e = 0.0f32;
        let mut low_e = 0.0f32;
        let mut bark_e = 0.0f32;
        let mut form_e = 0.0f32;
        let mut log_sum = 0.0f32;
        let mut top1 = 0.0f32;
        let mut top2 = 0.0f32;
        for bi in 0..16 {
            let freq = MUSIC_BINS_HZ[bi];
            let coeff = MUSIC_BINS_COEFF[bi];
            let mut s1 = 0.0f32;
            let mut s2 = 0.0f32;
            for i in 0..n {
                let s0 = frame[i * 2] + coeff * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            let m = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0).sqrt();
            tot += m;
            log_sum += (m + 1e-9).ln();
            if bi < 6 {
                f0_e += m;
            }
            if freq < 550.0 {
                low_e += m;
            } else if (650.0..=3500.0).contains(&freq) {
                form_e += m;
            }
            if (6..11).contains(&bi) {
                bark_e += m;
            }
            if m >= top1 {
                top2 = top1;
                top1 = m;
            } else if m > top2 {
                top2 = m;
            }
        }
        let inv_tot = 1.0 / (tot + 1e-9);
        let f0_ratio = f0_e * inv_tot;
        let low_ratio = low_e * inv_tot;
        let bark_ratio = bark_e * inv_tot;
        let _form_ratio = form_e * inv_tot;
        let top2_ratio = (top1 + top2) * inv_tot;
        let flatness = (log_sum / 16.0).exp() / (tot / 16.0 + 1e-9);

        // Unvoiced broadband breath puffs / wind turbulence & close-mic air hiss
        let is_breath = (flatness >= 0.54 && best_corr < 0.55) || (zcr >= 0.24 && best_corr < 0.55);
        // High/mid-pitched dog barks concentrate energy in 500–1450 Hz with weak human F0 (<380 Hz)
        let is_bark = bark_ratio >= 0.60 && f0_ratio <= 0.34 && top2_ratio >= 0.45 && zcr >= 0.075;

        VoicedFrameAnalysis {
            pitch_corr: best_corr,
            best_lag,
            zcr,
            crest,
            low_ratio,
            top2_ratio,
            is_breath,
            is_bark,
        }
    }

    /// Process a chunk of mono samples in-place, returning live `GateStatus` and processed RMS.
    pub fn process_block(&mut self, samples: &mut [f32], cfg: &VoiceSettings) -> (GateStatus, f32) {
        if samples.is_empty() {
            return (
                GateStatus {
                    level_db: -120.0,
                    threshold_db: if cfg.auto_sensitivity {
                        (self.noise_floor_db + 12.0).clamp(-50.0, -20.0)
                    } else {
                        cfg.threshold_db
                    },
                    noise_floor_db: self.noise_floor_db,
                    clipping: self.clip_hold_samples > 0,
                    open: false,
                    error: None,
                },
                0.0,
            );
        }

        // Measure raw pre-DSP mic level & snapshot raw samples for the 16-band spectrum analyzer
        self.pre_dsp_buf.clear();
        self.pre_dsp_buf.extend_from_slice(samples);
        let mut pre_dsp_sq = 0.0f32;
        for &s in samples.iter() {
            pre_dsp_sq += s * s;
        }
        let pre_dsp_rms = (pre_dsp_sq / samples.len() as f32).sqrt();

        // Real-time WebRTC AEC3 echo cancellation against the 48 kHz mixed speaker output
        // (`sounds.rs` -> `aec::push_render_48k_mono`), running FIRST on raw unclipped mic audio
        // BEFORE input gain / HPF / DPDFNet / RNNoise so speaker echo is never nonlinearly clipped.
        if !cfg!(test) {
            let native_sr = self.sample_rate.round() as u32;
            if native_sr == 48_000 {
                crate::aec::process_capture_48k_mono(samples, cfg.echo_cancellation);
            } else if cfg.echo_cancellation {
                let mut buf_48k = crate::sounds::resample_mono_f32(samples, native_sr, 48_000);
                crate::aec::process_capture_48k_mono(&mut buf_48k, true);
                let back = crate::sounds::resample_mono_f32(&buf_48k, 48_000, native_sr);
                for (dst, &src) in samples.iter_mut().zip(back.iter()) {
                    *dst = src;
                }
                if back.len() < samples.len() {
                    for dst in &mut samples[back.len()..] {
                        *dst = 0.0;
                    }
                }
            } else {
                // Keep far-end render queue drained while AEC is toggled off
                crate::aec::process_capture_48k_mono(&mut [], false);
            }
        }

        let input_gain = (cfg.input_volume / 100.0).clamp(0.0, 2.0);
        // Track pre-limiter input peak for live Mic Health clipping alert (~1.5s hold)
        let mut pre_peak = 0.0f32;
        let mut pre_ns_sq = 0.0f32;
        // 2nd-order Butterworth high-pass (~100 Hz, -12 dB/oct, Q = 0.7071) removes DC drift,
        // desk bumps, and TV subwoofer/room-mode boom while staying flat across human vocal fundamentals.
        let w0 = 2.0 * std::f32::consts::PI * 100.0 / self.sample_rate;
        let cos_w0 = w0.cos();
        let alpha_hp = w0.sin() / std::f32::consts::SQRT_2;
        let a0_inv = 1.0 / (1.0 + alpha_hp);
        let b0 = ((1.0 + cos_w0) * 0.5) * a0_inv;
        let b1 = -(1.0 + cos_w0) * a0_inv;
        let b2 = b0;
        let a1 = (-2.0 * cos_w0) * a0_inv;
        let a2 = (1.0 - alpha_hp) * a0_inv;
        for s in samples.iter_mut() {
            let x = *s * input_gain;
            let ax = x.abs();
            if ax > pre_peak {
                pre_peak = ax;
            }
            let y = b0 * x + b1 * self.hp_b1_in + b2 * self.hp_b2_in
                - a1 * self.hp_b1_out
                - a2 * self.hp_b2_out;
            self.hp_b2_in = self.hp_b1_in;
            self.hp_b1_in = x;
            self.hp_b2_out = self.hp_b1_out;
            self.hp_b1_out = y;
            self.hp_prev_in = x;
            self.hp_prev_out = y;
            *s = y;
            pre_ns_sq += y * y;
        }
        let pre_ns_rms = (pre_ns_sq / samples.len() as f32).sqrt();
        if pre_peak >= 0.96 {
            self.clip_hold_samples = (self.sample_rate * 1.5) as usize;
        } else {
            self.clip_hold_samples = self.clip_hold_samples.saturating_sub(samples.len());
        }

        let calibrating = !cfg!(test) && CALIBRATION_ACTIVE.load(Ordering::Relaxed);
        let voiceprint_active = !cfg!(test)
            && !calibrating
            && cfg.voiceprint_enabled
            && !cfg.voiceprint_embedding.is_empty()
            && voiceprint::is_model_downloaded();
        if calibrating || voiceprint_active {
            self.post_hpf_buf.clear();
            self.post_hpf_buf.extend_from_slice(samples);
        }

        // AI neural noise suppression:
        // - `maximum`: DPDFNet ONNX neural denoiser paired with `nnnoiseless` neural VAD
        //   (auto-falls back cleanly to RNNoise if the model isn't downloaded or exceeds CPU budget).
        // - `enhanced`: Xiph RNNoise (`nnnoiseless`) denoiser + neural VAD.
        let use_ai_ns = matches!(cfg.noise_suppression.as_str(), "enhanced" | "maximum");
        let listeners_active = someone_is_listening();
        // Only run heavy 48 kHz DPDFNet ONNX inference when someone is actually listening
        // (remote voice participants present, or user is monitoring/calibrating/hearing themselves).
        // When alone in a lobby, lightweight RNNoise (~0.3% CPU) keeps local speaking indicators alive.
        let is_max_ns = cfg.noise_suppression == "maximum" && listeners_active;
        if is_max_ns {
            self.ensure_dpdfnet_loaded(&cfg.dpdfnet_model);
        } else if cfg.noise_suppression != "maximum" && self.dpdfnet.is_some() {
            // Release ONNX state promptly when user switches away from Maximum
            self.dpdfnet = None;
            self.dpdfnet_loaded_id.clear();
            self.dpdfnet_fallback_reason = None;
        }
        if use_ai_ns {
            let frame_sz = nnnoiseless::DenoiseState::FRAME_SIZE; // 480 samples (10ms @ 48kHz)
            let native_sr = self.sample_rate.round() as u32;
            let needs_resample = native_sr != 48_000;
            let in_48k_len = if needs_resample {
                let in_48k = crate::sounds::resample_mono_f32(samples, native_sr, 48_000);
                for &s in &in_48k {
                    self.rn_in.push(s.clamp(-1.0, 1.0));
                }
                in_48k.len()
            } else {
                for &s in samples.iter() {
                    self.rn_in.push(s.clamp(-1.0, 1.0));
                }
                samples.len()
            };
            let min_frame_vad = if is_max_ns { 0.58 } else { 0.50 };
            let min_pitch = if is_max_ns { 0.38 } else { 0.34 };
            let max_zcr = if is_max_ns { 0.18 } else { 0.22 };
            let max_crest = if is_max_ns { 4.5 } else { 5.0 };
            let mut rn_in_scaled = [0.0f32; nnnoiseless::DenoiseState::FRAME_SIZE];
            let mut rn_out_scaled = [0.0f32; nnnoiseless::DenoiseState::FRAME_SIZE];
            let mut dpdf_out = [0.0f32; nnnoiseless::DenoiseState::FRAME_SIZE];

            while self.rn_in.len() >= frame_sz {
                let mut chunk_arr = [0.0f32; 480];
                for (dst, s) in chunk_arr.iter_mut().zip(self.rn_in.drain(..frame_sz)) {
                    *dst = s;
                }
                for (dst, &s) in rn_in_scaled.iter_mut().zip(chunk_arr.iter()) {
                    *dst = (s * 32768.0).clamp(-32768.0, 32767.0);
                }

                // Always run `nnnoiseless` to obtain its calibrated neural speech-probability VAD
                // (paired with DPDFNet in Maximum mode so keyboard clacks/impulses never open the gate).
                let vad = self.rnnoise.process_frame(&mut rn_out_scaled, &rn_in_scaled);

                let mut norm_frame = [0.0f32; 480];
                let mut used_dpdfnet = false;
                if is_max_ns {
                    // Only run heavy 48 kHz ONNX inference when speech or real voice-level signal is
                    // present (not quiet room/fan hum); wake immediately on VAD >= 0.14 or -36 dBFS
                    // with a crisp 0.9s hangover, never reset learned room stats, and use zero-latency
                    // RNNoise during the first 60ms of STFT/RNN warmup before crossfading to DPDFNet.
                    if vad >= 0.14
                        || self.gate_gain > 0.01
                        || self.hold_samples_left > 0
                        || pre_ns_rms >= 0.016
                    {
                        self.dpdfnet_active_hold = 90;
                    } else if self.dpdfnet_active_hold > 0 {
                        self.dpdfnet_active_hold -= 1;
                    }
                    if self.dpdfnet_active_hold > 0 {
                        if let Some(engine) = self.dpdfnet.as_mut() {
                            match engine.process_frame_48k(&chunk_arr, &mut dpdf_out) {
                                Ok(dur) => {
                                    let elapsed_ms = dur.as_secs_f32() * 1000.0;
                                    self.dpdfnet_avg_ms = if self.dpdfnet_avg_ms <= 0.01 {
                                        elapsed_ms
                                    } else {
                                        self.dpdfnet_avg_ms * 0.90 + elapsed_ms * 0.10
                                    };
                                    if elapsed_ms > 8.5 {
                                        self.dpdfnet_overbudget_streak =
                                            self.dpdfnet_overbudget_streak.saturating_add(1);
                                        if self.dpdfnet_overbudget_streak >= 8 {
                                            eprintln!(
                                                "[audio/dpdfnet] CPU budget exceeded ({:.1} ms/10ms frame); falling back to RNNoise",
                                                self.dpdfnet_avg_ms
                                            );
                                            self.dpdfnet = None;
                                            self.dpdfnet_fallback_reason = Some(format!(
                                                "CPU budget exceeded ({:.1}ms) — using RNNoise",
                                                self.dpdfnet_avg_ms
                                            ));
                                        }
                                    } else {
                                        self.dpdfnet_overbudget_streak = 0;
                                    }
                                    self.dpdfnet_active_streak =
                                        self.dpdfnet_active_streak.saturating_add(1);
                                    if self.dpdfnet_active_streak <= 6 {
                                        // Prime DPDFNet's causal STFT/RNN while outputting zero-latency RNNoise
                                        for (dst, &o) in
                                            norm_frame.iter_mut().zip(rn_out_scaled.iter())
                                        {
                                            *dst = o / 32768.0;
                                        }
                                    } else if self.dpdfnet_active_streak <= 10 {
                                        // Smooth 40ms crossfade from RNNoise into warmed-up DPDFNet
                                        let alpha =
                                            (self.dpdfnet_active_streak - 6) as f32 / 4.0;
                                        let inv = 1.0 - alpha;
                                        for ((dst, &rn), &dp) in norm_frame
                                            .iter_mut()
                                            .zip(rn_out_scaled.iter())
                                            .zip(dpdf_out.iter())
                                        {
                                            *dst = (rn / 32768.0) * inv + dp * alpha;
                                        }
                                        used_dpdfnet = true;
                                    } else {
                                        norm_frame.copy_from_slice(&dpdf_out);
                                        used_dpdfnet = true;
                                    }
                                }
                                Err(err) => {
                                    eprintln!("[audio/dpdfnet] inference error: {err}; falling back to RNNoise");
                                    self.dpdfnet = None;
                                    self.dpdfnet_fallback_reason =
                                        Some("Inference error — using RNNoise".into());
                                    self.dpdfnet_active_streak = 0;
                                }
                            }
                        }
                    } else {
                        self.dpdfnet_active_streak = 0;
                    }
                } else {
                    self.dpdfnet_active_streak = 0;
                }
                if !used_dpdfnet && self.dpdfnet_active_streak == 0 {
                    for (dst, &o) in norm_frame.iter_mut().zip(rn_out_scaled.iter()) {
                        *dst = o / 32768.0;
                    }
                }

                for &v in &norm_frame {
                    if self.pitch_win.len() >= 960 {
                        self.pitch_win.pop_front();
                    }
                    self.pitch_win.push_back(v);
                }
                for &v in &chunk_arr {
                    if self.raw_pitch_win.len() >= 960 {
                        self.raw_pitch_win.pop_front();
                    }
                    self.raw_pitch_win.push_back(v);
                }

                let silent_floor = pre_ns_rms < 0.004
                    && vad < 0.12
                    && self.gate_gain <= 0.01
                    && self.hold_samples_left == 0;
                let (post_a, raw_a) = if silent_floor {
                    (VoicedFrameAnalysis::default(), VoicedFrameAnalysis::default())
                } else {
                    (
                        Self::analyze_voiced_48k(&self.pitch_win, &norm_frame),
                        // Inspect the clean pre-NS frame & window for pure musical tones, breath puffs & dog barks
                        Self::analyze_voiced_48k(&self.raw_pitch_win, &chunk_arr),
                    )
                };
                let pitch_corr = post_a.pitch_corr;
                let zcr = post_a.zcr;
                let crest = post_a.crest;

                // Track quartz-locked instrument pitch stability (`|lag - prev| <= 4` AND `|lag - prev2| <= 4`,
                // tolerating 1-step lag quantization while rejecting monotonic vocal pitch glides!):
                // Piano strings stay locked to an exact period across frames with sine-like crest (<= 2.08),
                // whereas human "hmm" / "humph" vocal cords glide/inflect (`pitch_lock_frames == 0`) so they pass!
                let cur_lag = if raw_a.best_lag > 0 { raw_a.best_lag } else { post_a.best_lag };
                let cur_corr = raw_a.pitch_corr.max(post_a.pitch_corr);
                let near_prev = cur_lag > 0
                    && self.prev_pitch_lag > 0
                    && cur_lag.abs_diff(self.prev_pitch_lag) <= 4
                    && (self.prev2_pitch_lag == 0 || cur_lag.abs_diff(self.prev2_pitch_lag) <= 4);
                if near_prev && cur_corr >= 0.94 {
                    self.pitch_lock_frames = self.pitch_lock_frames.saturating_add(1).min(50);
                } else {
                    self.pitch_lock_frames = 0;
                }
                self.prev2_pitch_lag = self.prev_pitch_lag;
                self.prev_pitch_lag = cur_lag;
                if cur_lag > 0 && cur_corr >= 0.45 {
                    self.last_f0_hz = 48_000.0 / cur_lag as f32;
                } else {
                    self.last_f0_hz = 0.0;
                }

                let is_locked_tone = |a: &VoicedFrameAnalysis, lock: u8| -> bool {
                    lock >= 1
                        && a.pitch_corr >= 0.94
                        && a.crest <= 2.08
                        && a.top2_ratio >= 0.45
                        && a.low_ratio >= 0.74
                };
                let musical_reject =
                    is_locked_tone(&post_a, self.pitch_lock_frames)
                        || is_locked_tone(&raw_a, self.pitch_lock_frames);
                let breath_reject = post_a.is_breath || (raw_a.is_breath && pitch_corr < 0.50);
                if breath_reject {
                    self.breath_streak = self.breath_streak.saturating_add(1).min(50);
                } else {
                    self.breath_streak = 0;
                }
                let bark_reject = post_a.is_bark || raw_a.is_bark;
                let non_speech_reject = musical_reject || breath_reject || bark_reject;
                self.last_frame_musical = musical_reject;
                self.last_frame_breath = self.breath_streak >= 4;
                self.last_frame_bark = bark_reject;
                let is_voiced = !non_speech_reject
                    && pitch_corr >= min_pitch
                    && zcr <= max_zcr
                    && crest <= max_crest;
                self.last_voiced_score = self.last_voiced_score * 0.5 + pitch_corr * 0.5;
                self.raw_corr_smooth = self.raw_corr_smooth * 0.55 + raw_a.pitch_corr * 0.45;
                let eff_vad = if non_speech_reject { vad * 0.15 } else { vad };
                self.last_vad_prob = if eff_vad > self.last_vad_prob {
                    self.last_vad_prob * 0.40 + eff_vad * 0.60
                } else {
                    self.last_vad_prob * 0.72 + eff_vad * 0.28
                };

                // Require BOTH neural speech VAD AND periodic vocal harmonicity!
                // Any non-voiced click/clack, sustained breath puff, dog bark, or pitch-locked piano note
                // resets the attack counter immediately, while human "hmm" & "humph" glide cleanly through.
                if eff_vad >= min_frame_vad && is_voiced {
                    self.speech_frames = self.speech_frames.saturating_add(1).min(20);
                } else {
                    self.speech_frames = 0;
                }

                // Paired neural-VAD attenuation on non-voiced, musical, sustained breath & bark frames
                // (preserves short <40ms /h/, /f/, /ph/ consonants in "humph" while cutting sustained mic exhales!)
                let post_scale = if musical_reject || bark_reject {
                    0.06
                } else if self.breath_streak >= 4 {
                    0.08
                } else if used_dpdfnet || self.dpdfnet_active_streak > 0 {
                    if !is_voiced && vad < 0.35 {
                        (vad / 0.35).powi(2) * 0.30
                    } else {
                        1.0
                    }
                } else if is_max_ns && self.dpdfnet.is_none() && (!is_voiced && vad < 0.75) {
                    (vad * pitch_corr * 0.35).clamp(0.0, 0.20)
                } else if !is_voiced && vad < 0.40 {
                    (vad / 0.40).powi(2) * 0.20
                } else {
                    1.0
                };
                for &v in &norm_frame {
                    self.rn_out.push_back(v * post_scale);
                }
            }

            // Publish live runtime engine status for Voice Settings UI
            let status = if is_max_ns {
                if self.dpdfnet.is_some() {
                    let label = dpdfnet::model_info(&self.dpdfnet_loaded_id).label;
                    DenoiserRuntimeStatus {
                        active_engine: format!("DPDFNet · {label} + Neural VAD"),
                        fallback_reason: None,
                        avg_frame_ms: self.dpdfnet_avg_ms,
                    }
                } else {
                    DenoiserRuntimeStatus {
                        active_engine: "RNNoise (fallback)".into(),
                        fallback_reason: self.dpdfnet_fallback_reason.clone(),
                        avg_frame_ms: 0.0,
                    }
                }
            } else {
                DenoiserRuntimeStatus {
                    active_engine: "RNNoise (Enhanced)".into(),
                    fallback_reason: None,
                    avg_frame_ms: 0.0,
                }
            };
            if let Ok(mut g) = DENOISER_STATUS
                .get_or_init(|| Mutex::new(DenoiserRuntimeStatus::default()))
                .try_lock()
            {
                *g = status;
            }

            if needs_resample {
                let mut out_48k = Vec::with_capacity(in_48k_len);
                for _ in 0..in_48k_len {
                    out_48k.push(self.rn_out.pop_front().unwrap_or(0.0));
                }
                let back = crate::sounds::resample_mono_f32(&out_48k, 48_000, native_sr);
                for (dst, &src) in samples.iter_mut().zip(back.iter()) {
                    *dst = src;
                }
                if back.len() < samples.len() {
                    for dst in &mut samples[back.len()..] {
                        *dst = 0.0;
                    }
                }
            } else {
                for s in samples.iter_mut() {
                    *s = self.rn_out.pop_front().unwrap_or(0.0);
                }
            }
        } else {
            self.rn_in.clear();
            self.rn_out.clear();
            self.pitch_win.clear();
            self.raw_pitch_win.clear();
            self.prev_pitch_lag = 0;
            self.prev2_pitch_lag = 0;
            self.pitch_lock_frames = 0;
            self.speech_frames = 4;
            self.last_vad_prob = 1.0;
            self.last_voiced_score = 1.0;
            if let Ok(mut g) = DENOISER_STATUS
                .get_or_init(|| Mutex::new(DenoiserRuntimeStatus::default()))
                .try_lock()
            {
                *g = DenoiserRuntimeStatus {
                    active_engine: if cfg.noise_suppression == "standard" {
                        "Standard Expander".into()
                    } else {
                        "Off".into()
                    },
                    fallback_reason: None,
                    avg_frame_ms: 0.0,
                };
            }
        }

        let mut sum_sq = 0.0f32;
        for &s in samples.iter() {
            sum_sq += s * s;
        }
        let raw_rms = (sum_sq / samples.len() as f32).sqrt();
        let raw_db = if raw_rms > 1e-6 {
            (20.0 * raw_rms.log10()).clamp(-120.0, 0.0)
        } else {
            -120.0
        };

        let pre_ns_db = if pre_ns_rms > 1e-6 {
            (20.0 * pre_ns_rms.log10()).clamp(-120.0, 0.0)
        } else {
            -120.0
        };
        // Latency-aligned pre-NS level for exact DPDFNet2 dereverberation/suppression measurement
        // (DPDFNet2 48kHz HR has ~50ms = 5-frame STFT overlap-add + buffering latency).
        // Only apply 5-frame lag alignment once DPDFNet is warmed up and driving output.
        let dpdfnet_steady = is_max_ns && self.dpdfnet.is_some() && self.dpdfnet_active_streak > 12;
        let aligned_pre_db = if dpdfnet_steady {
            self.pre_ns_db_hist[0]
        } else {
            pre_ns_db
        };
        for i in 0..4 {
            self.pre_ns_db_hist[i] = self.pre_ns_db_hist[i + 1];
        }
        self.pre_ns_db_hist[4] = pre_ns_db;
        let inst_aligned_supp = if use_ai_ns && aligned_pre_db > -72.0 {
            (aligned_pre_db - raw_db).clamp(0.0, 48.0)
        } else {
            0.0
        };
        self.aligned_supp_smooth = self.aligned_supp_smooth * 0.55 + inst_aligned_supp * 0.45;

        // Adaptive room noise-floor estimator on post-RNNoise signal
        if !self.floor_initialized && raw_db > -115.0 {
            self.noise_floor_db = raw_db.clamp(-85.0, -34.0);
            self.floor_initialized = true;
        } else if raw_db < self.noise_floor_db {
            self.noise_floor_db = self.noise_floor_db * 0.90 + raw_db * 0.10;
        } else if raw_db < self.noise_floor_db + 12.0 {
            self.noise_floor_db = self.noise_floor_db * 0.985 + raw_db * 0.015;
        }
        self.noise_floor_db = self.noise_floor_db.clamp(-85.0, -30.0);

        // Look up any calibrated profile for the currently active input device
        let dev_key = if cfg.input_device.trim().is_empty() {
            "Default"
        } else {
            cfg.input_device.as_str()
        };
        let mic_profile = cfg.mic_profiles.get(dev_key);

        // Compute VAD gate BEFORE AGC so AGC boosting room hiss never false-triggers talking!
        // In AI NS modes, pair the post-NS floor with the live pre-NS TV/ambient tracker so distant
        // TV/movie dialogue (-50..-26 dB) never leaks through when post-NS silence hits -85 dB.
        let threshold_db = if cfg.auto_sensitivity {
            let base_thr = (self.noise_floor_db + 12.0).clamp(-52.0, -20.0);
            let cal_floor = mic_profile
                .map(|p| p.recommended_threshold_db.clamp(-54.0, -24.0))
                .unwrap_or(-42.0);
            if use_ai_ns {
                let tv_floor = if self.tv_present
                    || matches!(
                        self.bg_kind,
                        BackgroundNoiseKind::TvMedia | BackgroundNoiseKind::Music
                    )
                {
                    (self.ambient_peak_db + 3.0).clamp(cal_floor, -30.0)
                } else {
                    cal_floor
                };
                base_thr.max(tv_floor)
            } else {
                base_thr.max(cal_floor)
            }
        } else {
            cfg.threshold_db.clamp(-80.0, 0.0)
        };

        // Check whether detected vocal pitch matches the user's calibrated F0 range (if calibrated)
        let calibrated_pitch_match = mic_profile.is_some_and(|p| {
            self.last_f0_hz > 0.0
                && self.last_f0_hz >= (p.f0_min_hz - 28.0).max(75.0)
                && self.last_f0_hz <= (p.f0_max_hz + 40.0).min(420.0)
        });
        let cal_dpdf_offset = mic_profile
            .map(|p| p.dpdfnet_offset_db.clamp(4.0, 14.0))
            .unwrap_or(9.5);

        // Far-field TV / reverberant room-voice discriminator (active whenever TV/media room activity
        // is detected, independent of transient Breath/Bark pill holds):
        // Distant TV dialogue arrives smeared by room reverberation (`last_voiced_score < 0.72` or
        // `raw_corr_smooth < 0.72`) and/or heavily dereverberated by DPDFNet2 (`aligned_supp_smooth >= 16 dB`,
        // well above DPDFNet2's normal ~6-9 dB pass-through scaling on clean close-mic speech).
        // Never reject crystal-clear close-mic direct-path human speech (`raw_corr >= 0.75` & `voiced >= 0.72`).
        let strong_close_mic_voice = (self.raw_corr_smooth >= 0.75
            && self.last_voiced_score >= 0.72
            && self.last_vad_prob >= 0.75)
            || (calibrated_pitch_match
                && self.raw_corr_smooth >= 0.68
                && self.last_voiced_score >= 0.65
                && self.last_vad_prob >= 0.72);
        let far_field_tv_reject = dpdfnet_steady
            && self.tv_present
            && !strong_close_mic_voice
            && raw_db < -25.0
            && (self.aligned_supp_smooth >= (cal_dpdf_offset + 6.5).max(15.0)
                || self.raw_corr_smooth < 0.68
                || self.last_voiced_score < 0.68);
        let eff_threshold_db = if cfg.auto_sensitivity && dpdfnet_steady && self.tv_present {
            // Only raise auto-sensitivity threshold when DPDFNet is suppressing well above its
            // normal close-mic speech pass-through offset. Respect manual threshold_db!
            (threshold_db + (self.aligned_supp_smooth - (cal_dpdf_offset + 1.0)).max(0.0) * 0.65)
                .min(-28.0)
        } else {
            threshold_db
        };

        // Explosive-onset shock guard (e.g. sudden sharp dog bark / clap jumping +20 dB from quiet):
        // does NOT fire on soft /h/ breath onsets so "humph", "huh", and "hey" open without extra delay!
        let onset_jump_db = pre_ns_db - self.prev_pre_ns_db;
        if onset_jump_db >= 20.0 && self.prev_pre_ns_db < -48.0 && (self.last_frame_bark || pre_peak > 0.28) {
            self.impulse_shock_frames = 5;
        } else {
            self.impulse_shock_frames = self.impulse_shock_frames.saturating_sub(1);
        }
        self.prev_pre_ns_db = self.prev_pre_ns_db * 0.75 + pre_ns_db * 0.25;

        // Feed guided Mic + Voice Calibration session when active (non-blocking try_lock)
        if calibrating {
            let native_sr = self.sample_rate.round() as u32;
            if native_sr == 48_000 {
                voiceprint::decimate_48k_to_16k(&self.post_hpf_buf, &mut self.vp_decim_tmp);
            } else {
                self.vp_decim_tmp =
                    crate::sounds::resample_mono_f32(&self.post_hpf_buf, native_sr, 16_000);
            }
            let raw_bands = compute_spectrum_16(&self.pre_dsp_buf, self.sample_rate, input_gain);
            feed_calibration_frame(
                dev_key,
                pre_ns_db,
                raw_db,
                aligned_pre_db,
                dpdfnet_steady,
                self.last_vad_prob,
                self.last_voiced_score,
                self.last_f0_hz,
                &raw_bands,
                &self.vp_decim_tmp,
            );
        }

        // Feed rolling 1.015s 16 kHz buffer to the zero-idle-CPU background Voiceprint verifier
        // ONLY when voiceprint gating is enabled and speech/signal is present.
        let mut voiceprint_blocked = false;
        let mut vp_sim_live = -1.0f32;
        let mut vp_matched_live = false;
        if voiceprint_active {
            ensure_voiceprint_worker_started();
            let native_sr = self.sample_rate.round() as u32;
            if native_sr == 48_000 {
                voiceprint::decimate_48k_to_16k(&self.post_hpf_buf, &mut self.vp_decim_tmp);
            } else {
                self.vp_decim_tmp =
                    crate::sounds::resample_mono_f32(&self.post_hpf_buf, native_sr, 16_000);
            }
            for &s in &self.vp_decim_tmp {
                if self.vp_16k_ring.len() >= VOICEPRINT_WINDOW_SAMPLES_16K {
                    self.vp_16k_ring.pop_front();
                }
                self.vp_16k_ring.push_back(s);
            }
            self.vp_frames_since_submit = self.vp_frames_since_submit.saturating_add(1);
            let speech_energy =
                self.last_vad_prob >= 0.28 || pre_ns_rms >= 0.005 || self.gate_gain > 0.05;
            if speech_energy
                && self.vp_16k_ring.len() >= VOICEPRINT_WINDOW_SAMPLES_16K
                && self.vp_frames_since_submit >= 25
            {
                let mut snap = Vec::with_capacity(VOICEPRINT_WINDOW_SAMPLES_16K);
                snap.extend(self.vp_16k_ring.iter().copied());
                if submit_voiceprint_window(snap) {
                    self.vp_frames_since_submit = 0;
                }
            }

            let now_ms = monotonic_ms();
            let verified_until = VOICEPRINT_VERIFIED_UNTIL_MS.load(Ordering::Relaxed);
            let rejected_until = VOICEPRINT_REJECTED_UNTIL_MS.load(Ordering::Relaxed);
            vp_sim_live = f32::from_bits(VOICEPRINT_LIVE_SIM_BITS.load(Ordering::Relaxed));
            vp_matched_live = now_ms < verified_until;

            if cfg.capture_mode != "ptt" {
                if now_ms < verified_until {
                    // Verified as the enrolled user — let speech pass freely!
                    voiceprint_blocked = false;
                } else if now_ms < rejected_until {
                    // Recently verified as ANOTHER speaker (TV announcer / roommate) — block!
                    voiceprint_blocked = true;
                } else if cfg.voiceprint_strictness >= 0.45 {
                    // Strict mode: require an explicit positive voiceprint match before opening
                    voiceprint_blocked = true;
                }
            }
        } else if !self.vp_16k_ring.is_empty() {
            self.vp_16k_ring.clear();
            self.vp_frames_since_submit = 0;
        }

        // Require sustained voiced neural speech (20-30ms Enhanced / 40ms Maximum, +20ms on explosive shocks)
        // so rapid typing, desk impacts, mic breaths, far-field TV voices, and sharp barks NEVER pop open the gate!
        let ai_speech_ok = if use_ai_ns {
            let base_req = if is_max_ns {
                4
            } else if self.bg_kind == BackgroundNoiseKind::TvMedia {
                3
            } else {
                2
            };
            let req_frames = base_req + if self.impulse_shock_frames > 0 { 2 } else { 0 };
            let min_vad = if is_max_ns { 0.60 } else { 0.45 };
            !far_field_tv_reject
                && !voiceprint_blocked
                && self.speech_frames >= req_frames
                && self.last_vad_prob >= min_vad
        } else {
            !voiceprint_blocked
        };

        // Generous 350ms hold tail once genuine speech opens so unvoiced consonants & word endings stay crisp.
        // In Maximum (DPDFNet2) mode, DPDFNet2 naturally attenuates quiet close-mic speech relative to
        // raw input; compensate that calibrated pass-through offset ONLY for confirmed close-mic
        // direct-path human speech so manual/auto thresholds behave consistently with RNNoise.
        let gate_level_db = if is_max_ns && self.dpdfnet.is_some() && strong_close_mic_voice {
            raw_db + (aligned_pre_db - raw_db).clamp(0.0, cal_dpdf_offset)
        } else {
            raw_db
        };
        let hold_len = (self.sample_rate * 0.35) as usize;
        let open = if voiceprint_blocked {
            self.hold_samples_left = 0;
            false
        } else if gate_level_db >= eff_threshold_db && ai_speech_ok {
            self.hold_samples_left = hold_len;
            true
        } else if self.hold_samples_left > 0 {
            self.hold_samples_left = self.hold_samples_left.saturating_sub(samples.len());
            true
        } else {
            false
        };

        // Live TV / Music / Room Background Noise Classifier (updated on closed-gate frames only,
        // so the user's own close-mic voice never inflates the ambient room bed).
        let inst_supp_db = if use_ai_ns && pre_ns_rms > 0.00025 {
            (pre_ns_db - raw_db).clamp(0.0, 48.0)
        } else {
            0.0
        };
        if !open && !(self.speech_frames >= 2 && self.raw_corr_smooth >= 0.75) {
            if !self.ambient_initialized && pre_ns_db > -115.0 {
                self.ambient_raw_db = pre_ns_db.clamp(-85.0, -30.0);
                self.ambient_peak_db = self.ambient_raw_db;
                self.ambient_var_db = 0.0;
                self.ambient_initialized = true;
            } else if pre_ns_db > -115.0 {
                let dev = (pre_ns_db - self.ambient_raw_db).abs();
                self.ambient_raw_db = self.ambient_raw_db * 0.985 + pre_ns_db * 0.015;
                self.ambient_var_db = self.ambient_var_db * 0.98 + dev * 0.02;
                if pre_ns_db > self.ambient_peak_db {
                    self.ambient_peak_db = self.ambient_peak_db * 0.65 + pre_ns_db * 0.35;
                } else {
                    // ~3.5s slow peak decay so pauses between movie lines keep TV awareness steady
                    self.ambient_peak_db = (self.ambient_peak_db - 0.05).max(self.ambient_raw_db);
                }
            }
            let vad_hit = if pre_ns_db > -64.0 && self.last_vad_prob >= 0.35 {
                1.0
            } else {
                0.0
            };
            let music_hit = if pre_ns_db > -62.0 && self.last_frame_musical {
                1.0
            } else {
                0.0
            };
            let ns_hit_db = if dpdfnet_steady { 14.0 } else { 8.0 };
            let ns_hit = if pre_ns_db > -64.0 && inst_supp_db >= ns_hit_db {
                1.0
            } else {
                0.0
            };
            self.bg_vad_activity = self.bg_vad_activity * 0.992 + vad_hit * 0.008;
            self.bg_music_activity = self.bg_music_activity * 0.990 + music_hit * 0.010;
            self.bg_ns_activity = self.bg_ns_activity * 0.992 + ns_hit * 0.008;

            if pre_ns_db > -48.0 && self.last_frame_bark {
                self.bark_hold_frames = 140; // ~1.4s readable pill hold when a bark is blocked
            } else {
                self.bark_hold_frames = self.bark_hold_frames.saturating_sub(1);
            }
            if pre_ns_db > -52.0 && self.last_frame_breath {
                self.breath_hold_frames = 120; // ~1.2s readable pill hold when mic breath is blocked
            } else {
                self.breath_hold_frames = self.breath_hold_frames.saturating_sub(1);
            }

            self.tv_present = self.ambient_peak_db >= -58.0
                && self.ambient_var_db >= 1.6
                && (self.bg_vad_activity >= 0.04 || self.bg_ns_activity >= 0.10);

            self.bg_kind = if self.bark_hold_frames > 0 {
                BackgroundNoiseKind::Bark
            } else if self.breath_hold_frames > 0 {
                BackgroundNoiseKind::Breath
            } else if self.bg_music_activity >= 0.14 && self.ambient_peak_db >= -58.0 {
                BackgroundNoiseKind::Music
            } else if self.tv_present {
                BackgroundNoiseKind::TvMedia
            } else if self.ambient_raw_db >= -60.0
                && (self.bg_ns_activity >= 0.12 || self.ambient_peak_db >= -52.0)
            {
                BackgroundNoiseKind::Ambient
            } else {
                BackgroundNoiseKind::None
            };
        }

        // Downward-expander fallback for Standard mode (non-AI)
        let ns_attenuation = if cfg.noise_suppression == "standard" {
            let margin = raw_db - (self.noise_floor_db + 5.0);
            if margin < 0.0 {
                (10.0f32.powf((margin * 0.6).max(-18.0) / 20.0)).clamp(0.12, 1.0)
            } else {
                1.0
            }
        } else {
            1.0
        };

        // Automatic Gain Control targeting ~-18 dBFS (~0.125 RMS) ONLY during active speech
        if cfg.auto_gain_control && open && raw_rms > 0.002 {
            let desired = (0.125 / raw_rms).clamp(0.45, 4.0);
            let rate = if desired < self.agc_gain { 0.18 } else { 0.05 };
            self.agc_gain = self.agc_gain * (1.0 - rate) + desired * rate;
        } else if !cfg.auto_gain_control {
            self.agc_gain = 1.0;
        }

        // 30 ms VAD lookahead ring buffer (AI VAD mode only; bypassed in PTT so PTT stays ultra-low latency).
        // Preserves initial consonants ("t", "s", "k", "p", "ch") when speech confirms on frame 2-3
        // while keeping keyboard clacks completely gated out.
        let use_lookahead = cfg.capture_mode != "ptt" && use_ai_ns;
        let lookahead_target = if use_lookahead {
            (self.sample_rate * 0.030).round() as usize
        } else {
            0
        };
        if lookahead_target > 0 {
            for &s in samples.iter() {
                self.lookahead_buf.push_back(s);
            }
            while self.lookahead_buf.len() < lookahead_target + samples.len() {
                self.lookahead_buf.push_front(0.0);
            }
            for dst in samples.iter_mut() {
                *dst = self.lookahead_buf.pop_front().unwrap_or(0.0);
            }
            while self.lookahead_buf.len() > lookahead_target {
                self.lookahead_buf.pop_front();
            }
        } else if !self.lookahead_buf.is_empty() {
            self.lookahead_buf.clear();
        }

        // Smooth per-sample gate ramp (~4ms) + broadcast soft-knee compressor (2.5:1 above -18 dBFS)
        // + C1-continuous true-peak limiter (`sounds::soft_limit`) so loud laughs stay warm with zero hard clipping.
        let gate_active = if cfg.capture_mode == "ptt" {
            is_ptt_held()
        } else {
            open
        };
        let target_gate = if gate_active { 1.0f32 } else { 0.0f32 };
        let ramp_step = 1.0 / (self.sample_rate * 0.004).max(1.0);
        let comp_attack = 1.0 - (-1.0 / (self.sample_rate * 0.005).max(1.0)).exp();
        let comp_release = 1.0 - (-1.0 / (self.sample_rate * 0.080).max(1.0)).exp();
        const COMP_THRESH: f32 = 0.125; // ~-18 dBFS
        let total_gain = ns_attenuation * self.agc_gain;
        let mut post_sq = 0.0f32;
        for s in samples.iter_mut() {
            if self.gate_gain < target_gate {
                self.gate_gain = (self.gate_gain + ramp_step).min(target_gate);
            } else if self.gate_gain > target_gate {
                self.gate_gain = (self.gate_gain - ramp_step).max(target_gate);
            }
            let out = if self.gate_gain <= 1e-5 {
                self.comp_env *= 1.0 - comp_release;
                0.0
            } else {
                let driven = *s * total_gain;
                let level = driven.abs();
                let coeff = if level > self.comp_env {
                    comp_attack
                } else {
                    comp_release
                };
                self.comp_env += (level - self.comp_env) * coeff;
                let comp_gain = if self.comp_env > COMP_THRESH {
                    // 2.5:1 soft-knee broadcast compression above -18 dBFS
                    let over = self.comp_env / COMP_THRESH;
                    over.powf(-0.60)
                } else {
                    1.0
                };
                crate::sounds::soft_limit(driven * comp_gain * self.gate_gain)
            };
            *s = out;
            post_sq += out * out;
        }
        let post_rms = (post_sq / samples.len() as f32).sqrt().clamp(0.0, 1.0);

        // Compute live noise suppression attenuation (dB) between pre-NS and post-NS frames
        if use_ai_ns && pre_ns_rms > 0.00035 {
            let inst_ns_db = (20.0 * (pre_ns_rms / raw_rms.max(1e-5)).log10()).clamp(0.0, 42.0);
            self.ns_reduction_db_smooth = self.ns_reduction_db_smooth * 0.78 + inst_ns_db * 0.22;
        } else if cfg.noise_suppression == "standard" && ns_attenuation < 0.99 {
            let inst_ns_db = (-20.0 * ns_attenuation.max(0.05).log10()).clamp(0.0, 24.0);
            self.ns_reduction_db_smooth = self.ns_reduction_db_smooth * 0.78 + inst_ns_db * 0.22;
        } else {
            self.ns_reduction_db_smooth *= 0.88;
        }

        if !cfg!(test) && (MIC_MONITOR_ACTIVE.load(Ordering::Relaxed) || calibrating) {
            let inst_raw_bands = compute_spectrum_16(&self.pre_dsp_buf, self.sample_rate, input_gain);
            let inst_clean_bands = compute_spectrum_16(samples, self.sample_rate, 1.0);
            for i in 0..16 {
                let ra = if inst_raw_bands[i] > self.raw_bands_smooth[i] { 0.62 } else { 0.24 };
                self.raw_bands_smooth[i] = self.raw_bands_smooth[i] * (1.0 - ra) + inst_raw_bands[i] * ra;
                let ca = if inst_clean_bands[i] > self.clean_bands_smooth[i] { 0.68 } else { 0.26 };
                self.clean_bands_smooth[i] =
                    self.clean_bands_smooth[i] * (1.0 - ca) + inst_clean_bands[i] * ca;
                if self.clean_bands_smooth[i] >= self.peak_bands_hold[i] {
                    self.peak_bands_hold[i] = self.clean_bands_smooth[i];
                } else {
                    self.peak_bands_hold[i] = (self.peak_bands_hold[i] - 0.018).max(0.0);
                }
            }
            if let Ok(mut sc) = VOICE_SCOPE
                .get_or_init(|| Mutex::new(VoiceScopeSnapshot::default()))
                .try_lock()
            {
                let raw_in_db = rms_to_db((pre_dsp_rms * input_gain).max(pre_ns_rms));
                let clean_out_db = rms_to_db(post_rms);
                let spk_rms = crate::aec::current_render_rms();
                let spk_db = rms_to_db(spk_rms);
                let sample = ScopeSample {
                    raw_level: db_to_scope_norm(raw_in_db),
                    clean_level: db_to_scope_norm(clean_out_db),
                    speaker_level: db_to_scope_norm(spk_db),
                    gate_open: gate_active,
                };
                if sc.samples.len() >= SCOPE_HISTORY_LEN {
                    let drop_n = sc.samples.len() + 1 - SCOPE_HISTORY_LEN;
                    sc.samples.drain(..drop_n);
                }
                sc.samples.push(sample);
                sc.raw_bands = self.raw_bands_smooth;
                sc.clean_bands = self.clean_bands_smooth;
                sc.peak_bands = self.peak_bands_hold;
                sc.threshold_norm = db_to_scope_norm(threshold_db);
                sc.raw_db = raw_in_db;
                sc.clean_db = clean_out_db;
                sc.speaker_db = spk_db;
                sc.ns_reduction_db = self.ns_reduction_db_smooth;
                sc.aec_erle_db = crate::aec::current_erle_db();
                sc.hardware_aec = crate::aec::is_hardware_aec_active();
                sc.aec_enabled = cfg.echo_cancellation;
                sc.ns_label = if is_max_ns && self.dpdfnet.is_some() {
                    "DPDFNet".into()
                } else if use_ai_ns {
                    "RNNoise".into()
                } else if cfg.noise_suppression == "standard" {
                    "Expander".into()
                } else {
                    "Off".into()
                };
                sc.vad_prob = if use_ai_ns { self.last_vad_prob } else if gate_active { 1.0 } else { 0.0 };
                sc.agc_gain_db = if cfg.auto_gain_control {
                    20.0 * self.agc_gain.max(0.1).log10()
                } else {
                    0.0
                };
                sc.gate_open = gate_active;
                sc.clipping = self.clip_hold_samples > 0;
                sc.bg_noise_kind = self.bg_kind;
                sc.ambient_db = self.ambient_raw_db;
                sc.voiceprint_active = voiceprint_active;
                sc.voiceprint_sim = vp_sim_live;
                sc.voiceprint_matched = vp_matched_live;
                sc.voiceprint_blocked = voiceprint_blocked;
                sc.calibrated = mic_profile.is_some();
            }
        }

        (
            GateStatus {
                level_db: raw_db,
                threshold_db,
                noise_floor_db: self.noise_floor_db,
                clipping: self.clip_hold_samples > 0,
                open: gate_active,
                error: None,
            },
            post_rms,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LobbyEntry {
    pub id: String,
    pub name: String,
    pub host_name: String,
    pub owner_user_id: String,
    pub member_count: usize,
    pub bring_back: bool,
    pub mine: bool,
    pub is_live: bool,
    pub roster: Vec<VoiceParticipant>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VoiceParticipant {
    pub id: String,
    pub name: String,
    pub avatar_url: String,
    pub muted: bool,
    pub deafened: bool,
    pub speaking: bool,
    pub is_self: bool,
}

#[allow(dead_code)]
static SOUNDHOUSE_CONNECTED: AtomicBool = AtomicBool::new(false);
static SOUNDHOUSE_TX: OnceLock<Mutex<Option<Sender<Value>>>> = OnceLock::new();
static MIC_RMS_BITS: AtomicU32 = AtomicU32::new(0);
static MIC_MUTED: AtomicBool = AtomicBool::new(false);
static MIC_DEAFENED: AtomicBool = AtomicBool::new(false);
static PTT_HELD: AtomicBool = AtomicBool::new(false);
static VOICE_SETTINGS_HOLD: AtomicBool = AtomicBool::new(false);
static SINGING_HOLD_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static ACTIVITY_PITCH_ACTIVE: AtomicBool = AtomicBool::new(false);
type ActivityPitchCallback = Arc<dyn Fn(&[f32], f32) + Send + Sync>;
static ACTIVITY_PITCH_CB: OnceLock<Mutex<Option<ActivityPitchCallback>>> = OnceLock::new();

fn epoch_ms_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Holds the lobby voice mic muted while an activity (e.g. Encore) reports singing,
/// without toggling the user's own mute button. Auto-expires after 4.5s if the heartbeat stops.
pub fn set_singing_hold(on: bool) {
    if on {
        SINGING_HOLD_UNTIL_MS.store(epoch_ms_now().saturating_add(4_500), Ordering::Relaxed);
    } else {
        SINGING_HOLD_UNTIL_MS.store(0, Ordering::Relaxed);
    }
}

pub fn is_singing_hold() -> bool {
    let until = SINGING_HOLD_UNTIL_MS.load(Ordering::Relaxed);
    until > 0 && epoch_ms_now() < until
}

/// Starts tapping raw 48 kHz mono microphone PCM for a hosted singing activity (e.g. Encore).
/// Works even when the user's lobby mic is muted or they are not in a voice call.
/// Returns `"on"` on success or `"denied"` if OS microphone permission is denied.
pub fn start_activity_pitch(cb: ActivityPitchCallback) -> &'static str {
    #[cfg(target_os = "macos")]
    {
        if !cfg!(test) {
            let perm = macos_hw_aec::request_mic_permission();
            if perm <= 0 {
                return "denied";
            }
        }
    }
    if let Ok(mut g) = ACTIVITY_PITCH_CB.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(cb);
    }
    ACTIVITY_PITCH_ACTIVE.store(true, Ordering::SeqCst);
    if !cfg!(test) {
        start_mic_capture();
        notify_mic_lifecycle();
    }
    "on"
}

pub fn stop_activity_pitch() {
    ACTIVITY_PITCH_ACTIVE.store(false, Ordering::SeqCst);
    if let Ok(mut g) = ACTIVITY_PITCH_CB.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    notify_mic_lifecycle();
}

fn feed_activity_pitch(samples: &[f32], sample_rate: f32) {
    if !ACTIVITY_PITCH_ACTIVE.load(Ordering::Relaxed) || samples.is_empty() {
        return;
    }
    let cb = ACTIVITY_PITCH_CB
        .get_or_init(|| Mutex::new(None))
        .try_lock()
        .ok()
        .and_then(|g| g.clone());
    if let Some(cb) = cb {
        cb(samples, sample_rate);
    }
}

pub fn is_ptt_held() -> bool {
    PTT_HELD.load(Ordering::Relaxed)
}

#[allow(dead_code)]
pub fn set_ptt_held(held: bool) {
    PTT_HELD.store(held, Ordering::Relaxed);
}
static STREAM_VIDEO: AtomicBool = AtomicBool::new(false);
static STREAM_SCREEN: AtomicBool = AtomicBool::new(false);
static MIC_STARTED: AtomicBool = AtomicBool::new(false);
static MIC_IN_CALL: AtomicBool = AtomicBool::new(false);
static MIC_MONITOR_ACTIVE: AtomicBool = AtomicBool::new(false);
static REMOTE_LISTENERS_PRESENT: AtomicBool = AtomicBool::new(false);
static MIC_WAKE: OnceLock<(Mutex<u64>, std::sync::Condvar)> = OnceLock::new();
static VIDEO_TICK: AtomicU32 = AtomicU32::new(0);

/// Updated by `lobby_rtc::livekit_room` whenever human remote participants join/leave the room
/// so heavy voice DSP (DPDFNet ONNX) and outgoing Opus encoding can idle cleanly when alone.
pub fn set_remote_listeners_present(present: bool) {
    REMOTE_LISTENERS_PRESENT.store(present, Ordering::Relaxed);
}

fn someone_is_listening() -> bool {
    cfg!(test)
        || REMOTE_LISTENERS_PRESENT.load(Ordering::Relaxed)
        || HEAR_YOURSELF.load(Ordering::Relaxed)
        || MIC_MONITOR_ACTIVE.load(Ordering::Relaxed)
        || CALIBRATION_ACTIVE.load(Ordering::Relaxed)
}

fn mic_wake() -> &'static (Mutex<u64>, std::sync::Condvar) {
    MIC_WAKE.get_or_init(|| (Mutex::new(0), std::sync::Condvar::new()))
}

fn notify_mic_lifecycle() {
    let (lock, cvar) = mic_wake();
    if let Ok(mut g) = lock.lock() {
        *g = g.wrapping_add(1);
        cvar.notify_all();
    }
}

fn mic_is_needed() -> bool {
    MIC_IN_CALL.load(Ordering::Relaxed)
        || MIC_MONITOR_ACTIVE.load(Ordering::Relaxed)
        || HEAR_YOURSELF.load(Ordering::Relaxed)
        || CALIBRATION_ACTIVE.load(Ordering::Relaxed)
        || ACTIVITY_PITCH_ACTIVE.load(Ordering::Relaxed)
}

pub fn set_mic_in_call(in_call: bool) {
    if MIC_IN_CALL.swap(in_call, Ordering::Relaxed) != in_call {
        notify_mic_lifecycle();
    }
    if in_call {
        start_mic_capture();
    }
}

static VOICE_SETTINGS: OnceLock<Mutex<VoiceSettings>> = OnceLock::new();
static VOICE_SETTINGS_SNAP: OnceLock<ArcSwap<VoiceSettings>> = OnceLock::new();
static DENOISER_STATUS: OnceLock<Mutex<DenoiserRuntimeStatus>> = OnceLock::new();
static DPDFNET_MODEL_GEN: AtomicU64 = AtomicU64::new(1);
static VOICEPRINT_GEN: AtomicU64 = AtomicU64::new(1);

pub fn notify_voiceprint_changed() {
    VOICEPRINT_GEN.fetch_add(1, Ordering::SeqCst);
    VOICEPRINT_VERIFIED_UNTIL_MS.store(0, Ordering::Relaxed);
    VOICEPRINT_REJECTED_UNTIL_MS.store(0, Ordering::Relaxed);
    VOICEPRINT_LIVE_SIM_BITS.store((-1.0f32).to_bits(), Ordering::Relaxed);
}

static MONO_EPOCH: OnceLock<Instant> = OnceLock::new();
fn monotonic_ms() -> u64 {
    MONO_EPOCH
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis() as u64
}

// ── Tier 2: Background Speaker Voiceprint Verifier (0% idle CPU, 0ms audio-thread latency) ──
static VOICEPRINT_WORKER_STARTED: AtomicBool = AtomicBool::new(false);
static VOICEPRINT_JOB: OnceLock<(Mutex<Option<Vec<f32>>>, std::sync::Condvar)> = OnceLock::new();
static VOICEPRINT_LIVE_SIM_BITS: AtomicU32 = AtomicU32::new(0xBF80_0000); // -1.0f32
static VOICEPRINT_VERIFIED_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static VOICEPRINT_REJECTED_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

fn voiceprint_job_queue() -> &'static (Mutex<Option<Vec<f32>>>, std::sync::Condvar) {
    VOICEPRINT_JOB.get_or_init(|| (Mutex::new(None), std::sync::Condvar::new()))
}

fn submit_voiceprint_window(win_16k: Vec<f32>) -> bool {
    let (lock, cvar) = voiceprint_job_queue();
    if let Ok(mut slot) = lock.try_lock() {
        *slot = Some(win_16k);
        cvar.notify_one();
        true
    } else {
        false
    }
}

fn ensure_voiceprint_worker_started() {
    if VOICEPRINT_WORKER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("forma-voiceprint".into())
        .spawn(|| {
            let mut engine: Option<VoiceprintEngine> = None;
            let mut loaded_gen: u64 = 0;
            let (lock, cvar) = voiceprint_job_queue();
            loop {
                let job = {
                    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    while guard.is_none() {
                        guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                    }
                    guard.take()
                };
                let Some(win_16k) = job else {
                    continue;
                };
                let cfg = load_settings_snapshot();
                if !cfg.voiceprint_enabled || cfg.voiceprint_embedding.is_empty() {
                    engine = None;
                    continue;
                }
                let gen = VOICEPRINT_GEN.load(Ordering::Relaxed);
                if engine.is_none() || loaded_gen != gen {
                    loaded_gen = gen;
                    engine = None;
                    if voiceprint::is_model_downloaded() {
                        match VoiceprintEngine::load(&voiceprint::model_path()) {
                            Ok(eng) => {
                                eprintln!("[audio/voiceprint] loaded WeSpeaker CAM++ LM");
                                engine = Some(eng);
                            }
                            Err(err) => {
                                eprintln!("[audio/voiceprint] failed to load model: {err}");
                                continue;
                            }
                        }
                    } else {
                        continue;
                    }
                }
                let Some(eng) = engine.as_mut() else {
                    continue;
                };
                match eng.embed_window_16k(&win_16k) {
                    Ok((emb, _dur)) => {
                        let sim = voiceprint::cosine_similarity(&emb, &cfg.voiceprint_embedding);
                        VOICEPRINT_LIVE_SIM_BITS.store(sim.to_bits(), Ordering::Relaxed);
                        let now = monotonic_ms();
                        let thr = cfg.voiceprint_strictness.clamp(0.20, 0.60);
                        if sim >= thr {
                            VOICEPRINT_VERIFIED_UNTIL_MS.store(now + 3_500, Ordering::Relaxed);
                            VOICEPRINT_REJECTED_UNTIL_MS.store(0, Ordering::Relaxed);
                        } else if sim < (thr - 0.06).max(0.16) {
                            VOICEPRINT_REJECTED_UNTIL_MS.store(now + 1_800, Ordering::Relaxed);
                        }
                    }
                    Err(err) => {
                        eprintln!("[audio/voiceprint] inference error: {err}");
                    }
                }
            }
        })
        .ok();
}

// ── Tier 1 + 2: Guided 10-Second Mic Calibration + Voiceprint Enrollment ──
#[derive(Clone, Debug, PartialEq)]
pub enum CalibrationPhase {
    Idle,
    Quiet {
        progress: f32,
        remaining_secs: f32,
    },
    Speak {
        progress: f32,
        remaining_secs: f32,
        heard_speech_secs: f32,
    },
    Computing,
    Done {
        summary: String,
        voiceprint_enrolled: bool,
    },
    Error(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalibrationSnapshot {
    pub phase: CalibrationPhase,
    pub device_name: String,
}

impl Default for CalibrationSnapshot {
    fn default() -> Self {
        Self {
            phase: CalibrationPhase::Idle,
            device_name: "Default".into(),
        }
    }
}

struct CalibrationSession {
    active: bool,
    device_name: String,
    phase: CalibrationPhase,
    started_at: Instant,
    speak_started_at: Option<Instant>,
    quiet_db: Vec<f32>,
    quiet_band_sums: [f64; 16],
    quiet_band_count: usize,
    speech_pre_db: Vec<f32>,
    speech_dpdf_offsets: Vec<f32>,
    speech_f0s: Vec<f32>,
    speech_pcm_16k: Vec<f32>,
    heard_speech_frames: usize,
}

impl Default for CalibrationSession {
    fn default() -> Self {
        Self {
            active: false,
            device_name: "Default".into(),
            phase: CalibrationPhase::Idle,
            started_at: Instant::now(),
            speak_started_at: None,
            quiet_db: Vec::new(),
            quiet_band_sums: [0.0; 16],
            quiet_band_count: 0,
            speech_pre_db: Vec::new(),
            speech_dpdf_offsets: Vec::new(),
            speech_f0s: Vec::new(),
            speech_pcm_16k: Vec::new(),
            heard_speech_frames: 0,
        }
    }
}

static CALIBRATION_ACTIVE: AtomicBool = AtomicBool::new(false);
static CALIBRATION_STATE: OnceLock<Mutex<CalibrationSession>> = OnceLock::new();

fn calibration_cell() -> &'static Mutex<CalibrationSession> {
    CALIBRATION_STATE.get_or_init(|| Mutex::new(CalibrationSession::default()))
}

fn percentile_f32(vals: &[f32], q: f32) -> Option<f32> {
    if vals.is_empty() {
        return None;
    }
    let mut sorted: Vec<f32> = vals.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(|a, b| a.total_cmp(b));
    let idx = ((sorted.len() - 1) as f32 * q.clamp(0.0, 1.0)).round() as usize;
    Some(sorted[idx])
}

/// Start the 10-second guided Mic Calibration + Voiceprint Enrollment wizard.
/// Also kicks off the WeSpeaker CAM++ model download in the background if not yet downloaded.
pub fn start_voice_calibration() {
    let cfg = load_settings();
    let dev = if cfg.input_device.trim().is_empty() {
        "Default".to_string()
    } else {
        cfg.input_device
    };
    if !voiceprint::is_model_downloaded() {
        voiceprint::start_model_download(None);
    }
    if let Ok(mut s) = calibration_cell().lock() {
        *s = CalibrationSession {
            active: true,
            device_name: dev,
            phase: CalibrationPhase::Quiet {
                progress: 0.0,
                remaining_secs: 3.0,
            },
            started_at: Instant::now(),
            speak_started_at: None,
            quiet_db: Vec::with_capacity(350),
            quiet_band_sums: [0.0; 16],
            quiet_band_count: 0,
            speech_pre_db: Vec::with_capacity(800),
            speech_dpdf_offsets: Vec::with_capacity(800),
            speech_f0s: Vec::with_capacity(800),
            speech_pcm_16k: Vec::with_capacity(16_000 * 9),
            heard_speech_frames: 0,
        };
    }
    CALIBRATION_ACTIVE.store(true, Ordering::SeqCst);
    notify_mic_lifecycle();
    start_mic_capture();
}

pub fn cancel_voice_calibration() {
    CALIBRATION_ACTIVE.store(false, Ordering::SeqCst);
    if let Ok(mut s) = calibration_cell().lock() {
        s.active = false;
        s.phase = CalibrationPhase::Idle;
    }
    notify_mic_lifecycle();
}

pub fn calibration_status() -> CalibrationSnapshot {
    if let Ok(s) = calibration_cell().lock() {
        CalibrationSnapshot {
            phase: s.phase.clone(),
            device_name: s.device_name.clone(),
        }
    } else {
        CalibrationSnapshot::default()
    }
}

pub fn current_mic_profile() -> Option<MicCalibrationProfile> {
    let cfg = load_settings();
    let key = if cfg.input_device.trim().is_empty() {
        "Default"
    } else {
        cfg.input_device.as_str()
    };
    cfg.mic_profiles.get(key).cloned()
}

pub fn clear_voice_calibration() {
    let cur_dev = {
        let cfg = load_settings();
        if cfg.input_device.trim().is_empty() {
            "Default".to_string()
        } else {
            cfg.input_device
        }
    };
    update_settings(|s| {
        s.mic_profiles.remove(&cur_dev);
        s.voiceprint_enabled = false;
        s.voiceprint_embedding.clear();
        s.voiceprint_samples = 0;
    });
    notify_voiceprint_changed();
    if let Ok(mut s) = calibration_cell().lock() {
        s.active = false;
        s.phase = CalibrationPhase::Idle;
    }
}

#[allow(clippy::too_many_arguments)]
fn feed_calibration_frame(
    device_name: &str,
    pre_ns_db: f32,
    raw_db: f32,
    aligned_pre_db: f32,
    dpdfnet_steady: bool,
    vad: f32,
    voiced_score: f32,
    f0_hz: f32,
    raw_bands: &[f32; 16],
    pcm_16k: &[f32],
) {
    const QUIET_SECS: f32 = 3.0;
    const SPEAK_MIN_SECS: f32 = 5.0;
    const SPEAK_MAX_SECS: f32 = 8.0;

    let Ok(mut s) = calibration_cell().try_lock() else {
        return;
    };
    if !s.active {
        return;
    }
    if s.device_name.is_empty() {
        s.device_name = device_name.to_string();
    }

    match s.phase {
        CalibrationPhase::Quiet { .. } => {
            let elapsed = s.started_at.elapsed().as_secs_f32();
            if pre_ns_db > -115.0 {
                s.quiet_db.push(pre_ns_db);
            }
            for i in 0..16 {
                s.quiet_band_sums[i] += raw_bands[i] as f64;
            }
            s.quiet_band_count += 1;
            if elapsed >= QUIET_SECS {
                s.speak_started_at = Some(Instant::now());
                s.phase = CalibrationPhase::Speak {
                    progress: 0.0,
                    remaining_secs: SPEAK_MAX_SECS,
                    heard_speech_secs: 0.0,
                };
            } else {
                s.phase = CalibrationPhase::Quiet {
                    progress: (elapsed / QUIET_SECS).clamp(0.0, 1.0),
                    remaining_secs: (QUIET_SECS - elapsed).max(0.0),
                };
            }
        }
        CalibrationPhase::Speak { .. } => {
            let speak_elapsed = s
                .speak_started_at
                .map(|t| t.elapsed().as_secs_f32())
                .unwrap_or(0.0);
            let is_speech_frame = vad >= 0.35 || (voiced_score >= 0.48 && pre_ns_db > -52.0);
            if is_speech_frame {
                s.heard_speech_frames += 1;
                if pre_ns_db > -80.0 {
                    s.speech_pre_db.push(pre_ns_db);
                }
                if dpdfnet_steady && aligned_pre_db > -55.0 && raw_db > -75.0 {
                    let off = (aligned_pre_db - raw_db).clamp(0.0, 18.0);
                    s.speech_dpdf_offsets.push(off);
                }
                if (75.0..=400.0).contains(&f0_hz) && voiced_score >= 0.50 {
                    s.speech_f0s.push(f0_hz);
                }
            }
            // Keep full continuous 16 kHz audio during speaking phase so WeSpeaker sees natural phrasing
            if s.speech_pcm_16k.len() < 16_000 * 10 {
                s.speech_pcm_16k.extend_from_slice(pcm_16k);
            }
            let heard_secs = s.heard_speech_frames as f32 * 0.01;
            let done_early = speak_elapsed >= SPEAK_MIN_SECS && heard_secs >= 3.2;
            let timed_out = speak_elapsed >= SPEAK_MAX_SECS;
            if done_early || timed_out {
                s.active = false;
                s.phase = CalibrationPhase::Computing;
                CALIBRATION_ACTIVE.store(false, Ordering::SeqCst);

                let dev = s.device_name.clone();
                let quiet_db = std::mem::take(&mut s.quiet_db);
                let quiet_band_sums = s.quiet_band_sums;
                let quiet_band_count = s.quiet_band_count.max(1);
                let speech_pre_db = std::mem::take(&mut s.speech_pre_db);
                let speech_dpdf_offsets = std::mem::take(&mut s.speech_dpdf_offsets);
                let speech_f0s = std::mem::take(&mut s.speech_f0s);
                let speech_pcm_16k = std::mem::take(&mut s.speech_pcm_16k);

                std::thread::Builder::new()
                    .name("forma-voice-cal".into())
                    .spawn(move || {
                        finalize_voice_calibration(
                            dev,
                            quiet_db,
                            quiet_band_sums,
                            quiet_band_count,
                            speech_pre_db,
                            speech_dpdf_offsets,
                            speech_f0s,
                            speech_pcm_16k,
                        );
                    })
                    .ok();
            } else {
                let progress = (speak_elapsed / SPEAK_MAX_SECS)
                    .max(heard_secs / 3.5)
                    .clamp(0.0, 0.99);
                s.phase = CalibrationPhase::Speak {
                    progress,
                    remaining_secs: (SPEAK_MAX_SECS - speak_elapsed).max(0.0),
                    heard_speech_secs: heard_secs,
                };
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn finalize_voice_calibration(
    device_name: String,
    quiet_db: Vec<f32>,
    quiet_band_sums: [f64; 16],
    quiet_band_count: usize,
    speech_pre_db: Vec<f32>,
    speech_dpdf_offsets: Vec<f32>,
    speech_f0s: Vec<f32>,
    speech_pcm_16k: Vec<f32>,
) {
    if speech_pre_db.len() < 45 {
        if let Ok(mut s) = calibration_cell().lock() {
            s.phase = CalibrationPhase::Error(
                "Didn't hear enough speech — talk naturally for a few seconds and try again.".into(),
            );
        }
        return;
    }

    let room_floor_db = percentile_f32(&quiet_db, 0.70)
        .unwrap_or(-62.0)
        .clamp(-85.0, -30.0);
    let room_peak_db = percentile_f32(&quiet_db, 0.95)
        .unwrap_or(room_floor_db + 6.0)
        .clamp(room_floor_db, -22.0);
    let mut room_bands = [0.0f32; 16];
    for i in 0..16 {
        room_bands[i] = (quiet_band_sums[i] / quiet_band_count as f64) as f32;
    }

    let speech_soft_db = percentile_f32(&speech_pre_db, 0.15)
        .unwrap_or(-36.0)
        .clamp(-58.0, -10.0);
    let speech_median_db = percentile_f32(&speech_pre_db, 0.50)
        .unwrap_or(-26.0)
        .clamp(-50.0, -6.0);
    let speech_loud_db = percentile_f32(&speech_pre_db, 0.90)
        .unwrap_or(-18.0)
        .clamp(-42.0, -1.0);

    let f0_min_hz = percentile_f32(&speech_f0s, 0.10)
        .unwrap_or(95.0)
        .clamp(80.0, 280.0);
    let f0_max_hz = percentile_f32(&speech_f0s, 0.90)
        .unwrap_or(240.0)
        .clamp(f0_min_hz + 35.0, 380.0);

    let dpdfnet_offset_db = percentile_f32(&speech_dpdf_offsets, 0.55)
        .unwrap_or(8.5)
        .clamp(5.0, 14.0);

    // Place the recommended threshold cleanly between ambient room peak and the user's soft speech
    let recommended_threshold_db = if speech_soft_db > room_peak_db + 4.0 {
        (room_peak_db + (speech_soft_db - room_peak_db) * 0.42).clamp(-54.0, -24.0)
    } else {
        (speech_soft_db - 4.0).clamp(-54.0, -26.0)
    };

    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let profile = MicCalibrationProfile {
        room_floor_db,
        room_peak_db,
        room_bands,
        speech_soft_db,
        speech_median_db,
        speech_loud_db,
        f0_min_hz,
        f0_max_hz,
        dpdfnet_offset_db,
        recommended_threshold_db,
        calibrated_at: now_unix,
    };

    // Tier 2: Build 512-dim speaker voiceprint centroid if WeSpeaker CAM++ model is downloaded
    let mut enrolled_emb: Option<(Vec<f32>, usize)> = None;
    if voiceprint::is_model_downloaded() && speech_pcm_16k.len() >= VOICEPRINT_WINDOW_SAMPLES_16K {
        match VoiceprintEngine::load(&voiceprint::model_path())
            .and_then(|mut eng| eng.enroll_from_pcm_16k(&speech_pcm_16k))
        {
            Ok((emb, n_wins)) => {
                eprintln!(
                    "[audio/voiceprint] enrolled speaker voiceprint from {n_wins} windows (dim={})",
                    emb.len()
                );
                enrolled_emb = Some((emb, n_wins));
            }
            Err(err) => {
                eprintln!("[audio/voiceprint] enrollment skipped: {err}");
            }
        }
    }

    let vp_enrolled = enrolled_emb.is_some();
    let vp_wins = enrolled_emb.as_ref().map(|(_, n)| *n).unwrap_or(0);
    let dev_key = device_name.clone();
    update_settings(move |s| {
        s.mic_profiles.insert(dev_key, profile.clone());
        s.threshold_db = recommended_threshold_db.round();
        if let Some((emb, n_wins)) = enrolled_emb {
            s.voiceprint_embedding = emb;
            s.voiceprint_samples = n_wins;
            s.voiceprint_enabled = true;
        }
    });
    notify_voiceprint_changed();

    let summary = if vp_enrolled {
        format!(
            "Calibrated for {} · Room {:.0} dB · Voice {:.0} to {:.0} dB · Voiceprint ready ({} samples)",
            device_name, room_floor_db, speech_soft_db, speech_loud_db, vp_wins
        )
    } else {
        format!(
            "Calibrated for {} · Room {:.0} dB · Voice {:.0} to {:.0} dB (download Voiceprint model to filter other speakers)",
            device_name, room_floor_db, speech_soft_db, speech_loud_db
        )
    };
    if let Ok(mut s) = calibration_cell().lock() {
        s.phase = CalibrationPhase::Done {
            summary,
            voiceprint_enrolled: vp_enrolled,
        };
    }
}
static GATE_STATUS: OnceLock<Mutex<GateStatus>> = OnceLock::new();
static HEAR_YOURSELF: AtomicBool = AtomicBool::new(false);
static AUDIO_STREAM_GEN: AtomicU64 = AtomicU64::new(1);
static MONITOR_GEN: AtomicU64 = AtomicU64::new(1);

pub fn notify_dpdfnet_model_changed() {
    DPDFNET_MODEL_GEN.fetch_add(1, Ordering::SeqCst);
}

pub fn denoiser_runtime_status() -> DenoiserRuntimeStatus {
    DENOISER_STATUS
        .get_or_init(|| Mutex::new(DenoiserRuntimeStatus::default()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn is_parity_mode() -> bool {
    std::env::var("FORMA_PARITY_PORT")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

fn settings_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("tawks")
            .join("forma_voice_settings.json"),
    )
}

fn load_settings_from_disk() -> VoiceSettings {
    if cfg!(test) || is_parity_mode() {
        return VoiceSettings::default();
    }
    let Some(p) = settings_path() else {
        return VoiceSettings::default();
    };
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_settings_to_disk(s: &VoiceSettings) {
    if cfg!(test) || is_parity_mode() {
        return;
    }
    let Some(p) = settings_path() else {
        return;
    };
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json_s) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(p, json_s);
    }
}

fn settings_snapshot_cell() -> &'static ArcSwap<VoiceSettings> {
    VOICE_SETTINGS_SNAP.get_or_init(|| {
        let loaded = load_settings_from_disk();
        crate::sounds::set_output_volume(loaded.output_volume);
        ArcSwap::from_pointee(loaded)
    })
}

/// Lock-free snapshot read suitable for audio DSP threads.
pub fn load_settings_snapshot() -> Arc<VoiceSettings> {
    settings_snapshot_cell().load_full()
}

pub fn load_settings() -> VoiceSettings {
    let cell = VOICE_SETTINGS.get_or_init(|| {
        let loaded = load_settings_from_disk();
        crate::sounds::set_output_volume(loaded.output_volume);
        settings_snapshot_cell().store(Arc::new(loaded.clone()));
        Mutex::new(loaded)
    });
    cell.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn update_settings(f: impl FnOnce(&mut VoiceSettings)) -> VoiceSettings {
    let cell = VOICE_SETTINGS.get_or_init(|| {
        let loaded = load_settings_from_disk();
        crate::sounds::set_output_volume(loaded.output_volume);
        settings_snapshot_cell().store(Arc::new(loaded.clone()));
        Mutex::new(loaded)
    });
    let (next, device_changed, out_changed, model_changed) = {
        let mut g = cell.lock().unwrap_or_else(|e| e.into_inner());
        let prev_in = g.input_device.clone();
        let prev_out = g.output_device.clone();
        let prev_model = g.dpdfnet_model.clone();
        let prev_aec = g.echo_cancellation;
        f(&mut g);
        let out_changed = g.output_device != prev_out;
        let changed = g.input_device != prev_in || out_changed || g.echo_cancellation != prev_aec;
        let model_changed = g.dpdfnet_model != prev_model;
        (g.clone(), changed, out_changed, model_changed)
    };
    settings_snapshot_cell().store(Arc::new(next.clone()));
    crate::sounds::set_output_volume(next.output_volume);
    crate::sounds::set_auto_ducking(next.auto_ducking);
    save_settings_to_disk(&next);
    crate::desktop::sync_global_bindings();
    if model_changed {
        notify_dpdfnet_model_changed();
    }
    if out_changed {
        crate::sounds::notify_output_device_changed();
    }
    if device_changed {
        AUDIO_STREAM_GEN.fetch_add(1, Ordering::SeqCst);
    }
    next
}

pub fn reset_settings() -> VoiceSettings {
    update_settings(|s| *s = VoiceSettings::default())
}

#[cfg(test)]
pub fn reset_for_tests() {
    let def = VoiceSettings::default();
    let mut g = VOICE_SETTINGS
        .get_or_init(|| Mutex::new(def.clone()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *g = def.clone();
    settings_snapshot_cell().store(Arc::new(def));
    HEAR_YOURSELF.store(false, Ordering::Relaxed);
    VOICE_SETTINGS_HOLD.store(false, Ordering::Relaxed);
}

pub fn set_voice_settings_hold(active: bool) {
    let prev = VOICE_SETTINGS_HOLD.swap(active, Ordering::SeqCst);
    if prev != active {
        crate::lobby_rtc::set_voice_settings_muted(active);
    }
}

pub fn is_voice_settings_hold() -> bool {
    VOICE_SETTINGS_HOLD.load(Ordering::Relaxed)
}

pub fn current_gate_status() -> GateStatus {
    GATE_STATUS
        .get_or_init(|| Mutex::new(GateStatus::default()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn meter_percent_from_db(db: f32) -> f32 {
    (((db + 80.0) / 80.0) * 100.0).clamp(0.0, 100.0)
}

pub fn push_to_talk_key_label(binding: &str) -> String {
    match binding {
        "" => "Not set".into(),
        " " | "space" => "Space".into(),
        "mouse3" => "Mouse 3 (middle)".into(),
        s if s.starts_with("mouse") => format!("Mouse {}", &s[5..]),
        s if s.len() == 1 => s.to_ascii_uppercase(),
        s => {
            let mut chs = s.chars();
            match chs.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chs.as_str()),
                None => "T".into(),
            }
        }
    }
}

pub fn set_hear_yourself(enabled: bool) {
    let prev = HEAR_YOURSELF.swap(enabled, Ordering::SeqCst);
    notify_mic_lifecycle();
    if enabled {
        crate::sounds::ensure_audio_mixer();
        start_mic_capture();
    } else if prev {
        crate::sounds::remove_remote_audio("__hear_yourself__");
    }
}

pub fn is_hear_yourself() -> bool {
    HEAR_YOURSELF.load(Ordering::Relaxed)
}

/// Start a periodic UI callback (~60ms) delivering live `GateStatus` updates while the Voice
/// settings panel is mounted. Returns a generation token to pass to `stop_mic_monitor`.
pub fn start_mic_monitor(on_tick: impl Fn(GateStatus) + 'static) -> u64 {
    let gen = MONITOR_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return gen;
    }
    MIC_MONITOR_ACTIVE.store(true, Ordering::Relaxed);
    notify_mic_lifecycle();
    start_mic_capture();
    thread_local! {
        static MONITOR_CB: std::cell::RefCell<Option<(u64, Box<dyn Fn(GateStatus)>)>> =
            const { std::cell::RefCell::new(None) };
    }
    MONITOR_CB.with(|cell| {
        *cell.borrow_mut() = Some((gen, Box::new(on_tick)));
    });
    let in_flight = Arc::new(AtomicBool::new(false));
    forma_core::spawn_bg(move || {
        while MONITOR_GEN.load(Ordering::Relaxed) == gen {
            if !in_flight.swap(true, Ordering::AcqRel) {
                let st = current_gate_status();
                let flag = in_flight.clone();
                forma_core::post_ui_task(move || {
                    MONITOR_CB.with(|cell| {
                        if let Some((cb_gen, f)) = cell.borrow().as_ref() {
                            if *cb_gen == gen {
                                f(st);
                            }
                        }
                    });
                    flag.store(false, Ordering::Release);
                });
            }
            std::thread::sleep(Duration::from_millis(33));
        }
        forma_core::post_ui_task(move || {
            MONITOR_CB.with(|cell| {
                if cell.borrow().as_ref().is_some_and(|(g, _)| *g == gen) {
                    *cell.borrow_mut() = None;
                }
            });
        });
    });
    gen
}

pub fn stop_mic_monitor(gen: u64) {
    if MONITOR_GEN
        .compare_exchange(gen, gen + 1, Ordering::SeqCst, Ordering::Relaxed)
        .is_ok()
    {
        MIC_MONITOR_ACTIVE.store(false, Ordering::Relaxed);
        notify_mic_lifecycle();
    }
    set_hear_yourself(false);
}

#[allow(dead_code)]
pub fn soundhouse_status_label() -> String {
    let snap = crate::lobby_rtc::snapshot();
    if snap.livekit_connected {
        format!("LiveKit · {}", if snap.livekit_room.is_empty() { "Connected" } else { &snap.livekit_room })
    } else if snap.soundhouse_connected || SOUNDHOUSE_CONNECTED.load(Ordering::Relaxed) {
        "Soundhouse WS · Connected".into()
    } else if stack::soundhouse_ws_url().is_some() {
        "Soundhouse WS · Standby".into()
    } else {
        "Local Voice Preview".into()
    }
}

pub fn current_mic_level() -> f32 {
    if MIC_MUTED.load(Ordering::Relaxed) || MIC_DEAFENED.load(Ordering::Relaxed) {
        return 0.0;
    }
    f32::from_bits(MIC_RMS_BITS.load(Ordering::Relaxed))
}

#[allow(dead_code)]
pub fn current_device_name() -> String {
    let cur = load_settings().input_device;
    if cur.is_empty() {
        "Default".into()
    } else {
        cur
    }
}

pub fn list_input_devices() -> Vec<String> {
    let mut names = vec!["Default".to_string()];
    if !cfg!(test) {
        let host = cpal::default_host();
        if let Ok(devs) = host.input_devices() {
            for d in devs {
                if let Ok(name) = d.name() {
                    let t = name.trim();
                    if !t.is_empty() && !names.iter().any(|x| x == t) {
                        names.push(t.to_string());
                    }
                }
            }
        }
    }
    names
}

pub fn list_output_devices() -> Vec<String> {
    let mut names = vec!["Default".to_string()];
    if !cfg!(test) {
        let host = cpal::default_host();
        if let Ok(devs) = host.output_devices() {
            for d in devs {
                if let Ok(name) = d.name() {
                    let t = name.trim();
                    if !t.is_empty() && !names.iter().any(|x| x == t) {
                        names.push(t.to_string());
                    }
                }
            }
        }
    }
    names
}

#[allow(dead_code)]
pub fn cycle_input_device() -> String {
    let devs = list_input_devices();
    let cur = current_device_name();
    let idx = devs.iter().position(|n| n == &cur).unwrap_or(0);
    let next = devs[(idx + 1) % devs.len()].clone();
    update_settings(|s| s.input_device = next.clone());
    next
}

fn find_input_device(host: &cpal::Host, desired: &str) -> Option<cpal::Device> {
    if !desired.is_empty() && !desired.eq_ignore_ascii_case("default") {
        if let Ok(devs) = host.input_devices() {
            for d in devs {
                if d.name().ok().as_deref() == Some(desired) {
                    return Some(d);
                }
            }
        }
    }
    host.default_input_device()
}

/// Play a crisp C5-E5-G5 test chime on the selected output device at the configured output volume!
pub fn play_test_sound() {
    crate::sounds::play_test_chime();
}

pub fn set_voice_flags(muted: bool, deafened: bool, camera: bool, screen: bool) {
    MIC_MUTED.store(muted, Ordering::Relaxed);
    MIC_DEAFENED.store(deafened, Ordering::Relaxed);
    STREAM_VIDEO.store(camera, Ordering::Relaxed);
    STREAM_SCREEN.store(screen, Ordering::Relaxed);
    crate::lobby_rtc::update_mute_deaf(muted, deafened);
    send_soundhouse(json!({
        "type": "update_deafened",
        "deafened": deafened,
        "muted": muted,
    }));
    send_soundhouse(json!({
        "type": "update_streams",
        "screen": screen,
        "camera": camera,
    }));
    render_lobby_video_frame();
}

#[allow(dead_code)]
pub fn join_lobby_ws(lobby_id: &str) {
    crate::lobby_rtc::join_lobby(lobby_id, lobby_id);
    render_lobby_video_frame();
}

#[allow(dead_code)]
pub fn leave_lobby_ws() {
    crate::lobby_rtc::leave_lobby();
    render_lobby_video_frame();
}

fn send_soundhouse(msg: Value) {
    if let Some(tx) = SOUNDHOUSE_TX
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
    {
        let _ = tx.send(msg);
    }
}

#[allow(dead_code)]
pub fn start_soundhouse_client() {
    crate::lobby_rtc::start_soundhouse_bridge();
}

#[cfg(target_os = "macos")]
mod macos_hw_aec {
    use std::ffi::{c_char, c_void, CString};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    type FormaVoicePcmCallback =
        extern "C" fn(samples: *const f32, count: usize, user_data: *mut c_void);

    extern "C" {
        fn forma_macos_request_mic_permission() -> i32;
        fn forma_macos_voice_aec_start(
            device_name_utf8: *const c_char,
            callback: FormaVoicePcmCallback,
            user_data: *mut c_void,
        ) -> *mut c_void;
        fn forma_macos_voice_aec_stop(handle: *mut c_void);
    }

    pub fn request_mic_permission() -> i32 {
        unsafe { forma_macos_request_mic_permission() }
    }

    struct CallbackCtx {
        producer: rtrb::Producer<f32>,
        frames: Arc<AtomicUsize>,
        pending: AtomicUsize,
        wake_thread: Arc<std::sync::OnceLock<std::thread::Thread>>,
    }

    extern "C" fn pcm_cb(samples: *const f32, count: usize, user_data: *mut c_void) {
        if samples.is_null() || user_data.is_null() || count == 0 {
            return;
        }
        unsafe {
            let ctx = &mut *(user_data as *mut CallbackCtx);
            ctx.frames.fetch_add(count, Ordering::Relaxed);
            let slice = std::slice::from_raw_parts(samples, count);
            for &s in slice {
                let _ = ctx.producer.push(s);
            }
            let queued = ctx.pending.fetch_add(count, Ordering::Relaxed) + count;
            // Batch 20ms (960 samples @ 48 kHz = 1 Opus frame) per DSP wakeup to halve thread wakeups
            // with zero added Opus latency, and avoid waking the thread at all while muted/idle.
            if queued >= 960 {
                ctx.pending.store(0, Ordering::Relaxed);
                let muted_idle = (super::MIC_MUTED.load(Ordering::Relaxed)
                    || super::MIC_DEAFENED.load(Ordering::Relaxed))
                    && !super::HEAR_YOURSELF.load(Ordering::Relaxed)
                    && !super::MIC_MONITOR_ACTIVE.load(Ordering::Relaxed)
                    && !super::CALIBRATION_ACTIVE.load(Ordering::Relaxed)
                    && !super::ACTIVITY_PITCH_ACTIVE.load(Ordering::Relaxed);
                if !muted_idle {
                    if let Some(th) = ctx.wake_thread.get() {
                        th.unpark();
                    }
                }
            }
        }
    }

    pub struct MacosVoiceAecStream {
        handle: *mut c_void,
        ctx_box: *mut CallbackCtx,
        frames: Arc<AtomicUsize>,
    }

    // Only stopped/dropped from the owning `start_mic_capture` background thread.
    unsafe impl Send for MacosVoiceAecStream {}

    impl MacosVoiceAecStream {
        pub fn start(
            device_name: &str,
            producer: rtrb::Producer<f32>,
            wake_thread: Arc<std::sync::OnceLock<std::thread::Thread>>,
        ) -> Result<Self, rtrb::Producer<f32>> {
            let c_name = CString::new(device_name).ok();
            let ptr = c_name
                .as_ref()
                .map(|s| s.as_ptr())
                .unwrap_or(std::ptr::null());
            let frames = Arc::new(AtomicUsize::new(0));
            let ctx_box = Box::into_raw(Box::new(CallbackCtx {
                producer,
                frames: frames.clone(),
                pending: AtomicUsize::new(0),
                wake_thread,
            }));
            let handle =
                unsafe { forma_macos_voice_aec_start(ptr, pcm_cb, ctx_box as *mut c_void) };
            if handle.is_null() {
                let ctx = unsafe { *Box::from_raw(ctx_box) };
                return Err(ctx.producer);
            }
            Ok(Self {
                handle,
                ctx_box,
                frames,
            })
        }

        pub fn frames_received(&self) -> usize {
            self.frames.load(Ordering::Relaxed)
        }
    }

    impl Drop for MacosVoiceAecStream {
        fn drop(&mut self) {
            unsafe {
                // Always stop CoreAudio callback BEFORE freeing the boxed CallbackCtx!
                forma_macos_voice_aec_stop(self.handle);
                let _ = Box::from_raw(self.ctx_box);
            }
        }
    }
}

/// Start live microphone capture + real-time DSP + optional "Hear yourself" loopback (routed
/// through `sounds.rs` so it shares the universal mixer and feeds the AEC reference).
/// On macOS, uses CoreAudio `VoiceProcessingIO` hardware system-wide AEC when Echo Cancellation is on,
/// falling back cleanly to `cpal` + WebRTC AEC3.
pub fn start_mic_capture() {
    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    if MIC_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    forma_core::spawn_bg(move || {
        loop {
            // Tear down OS mic capture + ONNX DSP completely when neither in a call,
            // nor monitoring in Settings -> Voice, nor running "Hear yourself".
            if !mic_is_needed() {
                MIC_RMS_BITS.store(0, Ordering::Relaxed);
                crate::aec::set_hardware_aec_active(false);
                let (lock, cvar) = mic_wake();
                let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
                while !mic_is_needed() {
                    g = cvar.wait(g).unwrap_or_else(|e| e.into_inner());
                }
            }
            let gen = AUDIO_STREAM_GEN.load(Ordering::SeqCst);
            let cfg_snap = load_settings();

            // 0. On macOS, explicitly verify/request TCC Microphone permission before opening
            //    CoreAudio so the user sees the OS permission prompt (or a clear Settings hint)
            //    rather than silent -120 dB zero frames.
            #[cfg(target_os = "macos")]
            {
                let perm = macos_hw_aec::request_mic_permission();
                if perm <= 0 {
                    eprintln!("[audio/mic] macOS microphone permission denied (status={perm})");
                    crate::aec::set_hardware_aec_active(false);
                    MIC_RMS_BITS.store(0, Ordering::Relaxed);
                    if let Ok(mut g) = GATE_STATUS.get_or_init(|| Mutex::new(GateStatus::default())).lock() {
                        *g = GateStatus {
                            level_db: -120.0,
                            threshold_db: cfg_snap.threshold_db,
                            noise_floor_db: -58.0,
                            clipping: false,
                            open: false,
                            error: Some(
                                "Microphone access denied — allow Tawks in System Settings → Privacy & Security → Microphone"
                                    .into(),
                            ),
                        };
                    }
                    let wait_start = Instant::now();
                    while AUDIO_STREAM_GEN.load(Ordering::SeqCst) == gen
                        && wait_start.elapsed() < Duration::from_millis(1500)
                    {
                        std::thread::sleep(Duration::from_millis(150));
                    }
                    continue;
                }
            }

            // 1. On macOS with Echo Cancellation enabled, prefer Apple's native `VoiceProcessingIO`
            //    AudioUnit for hardware-clock-locked, system-wide speaker echo cancellation.
            #[cfg(target_os = "macos")]
            if cfg_snap.echo_cancellation {
                let ring_cap = 9600; // 200 ms @ 48 kHz
                let (producer, mut consumer) = rtrb::RingBuffer::<f32>::new(ring_cap);
                let dsp_wake = Arc::new(OnceLock::<std::thread::Thread>::new());
                match macos_hw_aec::MacosVoiceAecStream::start(
                    &cfg_snap.input_device,
                    producer,
                    dsp_wake.clone(),
                ) {
                    Ok(hw_stream) => {
                        crate::aec::set_hardware_aec_active(true);
                        eprintln!(
                            "[audio/mic] opened macOS VoiceProcessingIO hardware AEC (48000Hz, 1ch, device='{}')",
                            cfg_snap.input_device
                        );
                        let dsp_stop = Arc::new(AtomicBool::new(false));
                        let dsp_stop_worker = dsp_stop.clone();
                        let dsp_wake_worker = dsp_wake.clone();
                        let dsp_thread = std::thread::Builder::new()
                            .name("forma-mic-dsp".into())
                            .spawn(move || {
                                let _ = dsp_wake_worker.set(std::thread::current());
                                let mut dsp = DspProcessor::new(48_000.0);
                                let mut raw_acc = Vec::<f32>::with_capacity(1920);
                                let mut work_48k = Vec::<f32>::with_capacity(480);
                                let mut rtc_batch = Vec::<f32>::with_capacity(960);
                                let mut dtx_tail_frames: u8 = 0;
                                while !dsp_stop_worker.load(Ordering::Relaxed) {
                                    let muted_idle = (MIC_MUTED.load(Ordering::Relaxed)
                                        || MIC_DEAFENED.load(Ordering::Relaxed))
                                        && !HEAR_YOURSELF.load(Ordering::Relaxed)
                                        && !MIC_MONITOR_ACTIVE.load(Ordering::Relaxed)
                                        && !CALIBRATION_ACTIVE.load(Ordering::Relaxed)
                                        && !ACTIVITY_PITCH_ACTIVE.load(Ordering::Relaxed);
                                    let avail = consumer.slots();
                                    if muted_idle {
                                        if avail > 0 {
                                            if let Ok(chunk) = consumer.read_chunk(avail) {
                                                chunk.commit_all();
                                            }
                                        }
                                        raw_acc.clear();
                                        rtc_batch.clear();
                                        dtx_tail_frames = 0;
                                        MIC_RMS_BITS.store(0, Ordering::Relaxed);
                                        std::thread::sleep(Duration::from_millis(200));
                                        continue;
                                    }
                                    if avail + raw_acc.len() < 960 {
                                        std::thread::park_timeout(Duration::from_millis(50));
                                        continue;
                                    }
                                    if avail > 0 {
                                        if let Ok(chunk) = consumer.read_chunk(avail.min(1920)) {
                                            let (a, b) = chunk.as_slices();
                                            raw_acc.extend_from_slice(a);
                                            raw_acc.extend_from_slice(b);
                                            chunk.commit_all();
                                        }
                                    }
                                    while raw_acc.len() >= 480 {
                                        work_48k.clear();
                                        work_48k.extend(raw_acc.drain(..480));
                                        feed_activity_pitch(&work_48k, 48_000.0);
                                        let cur = load_settings_snapshot();
                                        let (status, rms) = dsp.process_block(&mut work_48k, &cur);
                                        MIC_RMS_BITS.store(rms.to_bits(), Ordering::Relaxed);
                                        if let Ok(mut g) = GATE_STATUS
                                            .get_or_init(|| Mutex::new(GateStatus::default()))
                                            .try_lock()
                                        {
                                            *g = status;
                                        }
                                        if HEAR_YOURSELF.load(Ordering::Relaxed) {
                                            crate::sounds::push_remote_audio("__hear_yourself__", &work_48k);
                                        }
                                        let can_tx = REMOTE_LISTENERS_PRESENT.load(Ordering::Relaxed)
                                            && !MIC_MUTED.load(Ordering::Relaxed)
                                            && !MIC_DEAFENED.load(Ordering::Relaxed)
                                            && !VOICE_SETTINGS_HOLD.load(Ordering::Relaxed)
                                            && !is_singing_hold();
                                        if can_tx {
                                            if rms > 1e-6 {
                                                // Active speech: transmit and arm 120ms (12x10ms) DTX silence tail
                                                dtx_tail_frames = 12;
                                                rtc_batch.extend_from_slice(&work_48k);
                                            } else if dtx_tail_frames > 0 {
                                                dtx_tail_frames -= 1;
                                                rtc_batch.extend_from_slice(&work_48k);
                                            } else {
                                                rtc_batch.clear();
                                            }
                                            if rtc_batch.len() >= 960 {
                                                crate::lobby_rtc::feed_mic_pcm_f32(&rtc_batch[..960], 48_000);
                                                rtc_batch.drain(..960);
                                            }
                                        } else {
                                            rtc_batch.clear();
                                            dtx_tail_frames = 0;
                                        }
                                    }
                                }
                            })
                            .ok();

                        let started_at = Instant::now();
                        let mut fell_back_to_cpal = false;
                        while AUDIO_STREAM_GEN.load(Ordering::SeqCst) == gen && mic_is_needed() {
                            let got_frames = hw_stream.frames_received() > 0;
                            if !got_frames && started_at.elapsed() >= Duration::from_millis(1500) {
                                eprintln!(
                                    "[audio/mic] macOS VoiceProcessingIO delivered 0 frames after 1.5s; falling back to cpal + WebRTC AEC3"
                                );
                                fell_back_to_cpal = true;
                                break;
                            }
                            let wait = if got_frames {
                                Duration::from_secs(2)
                            } else {
                                Duration::from_millis(150)
                            };
                            let (lock, cvar) = mic_wake();
                            let g = lock.lock().unwrap_or_else(|e| e.into_inner());
                            let _ = cvar.wait_timeout(g, wait);
                        }
                        drop(hw_stream);
                        crate::aec::set_hardware_aec_active(false);
                        dsp_stop.store(true, Ordering::Relaxed);
                        if let Some(th) = dsp_wake.get() {
                            th.unpark();
                        }
                        if let Some(h) = dsp_thread {
                            let _ = h.join();
                        }
                        if !fell_back_to_cpal {
                            // Wait briefly for CoreAudio to tear down the VoiceProcessingIO aggregate
                            // before potentially re-opening it on settings change.
                            std::thread::sleep(Duration::from_millis(120));
                            continue;
                        }
                    }
                    Err(_) => {
                        crate::aec::set_hardware_aec_active(false);
                        eprintln!(
                            "[audio/mic] macOS VoiceProcessingIO unavailable for '{}'; falling back to cpal + WebRTC AEC3",
                            cfg_snap.input_device
                        );
                    }
                }
            } else {
                crate::aec::set_hardware_aec_active(false);
            }

            let host = cpal::default_host();
            let Some(device) = find_input_device(&host, &cfg_snap.input_device) else {
                if let Ok(mut g) = GATE_STATUS.get_or_init(|| Mutex::new(GateStatus::default())).lock() {
                    *g = GateStatus {
                        level_db: -120.0,
                        threshold_db: cfg_snap.threshold_db,
                        noise_floor_db: -58.0,
                        clipping: false,
                        open: false,
                        error: Some("No microphone device found".into()),
                    };
                }
                while AUDIO_STREAM_GEN.load(Ordering::SeqCst) == gen {
                    std::thread::sleep(Duration::from_millis(250));
                }
                continue;
            };
            // Prefer native 48 kHz input config so RNNoise runs with zero resampling overhead
            let in_cfg_opt = device
                .supported_input_configs()
                .ok()
                .and_then(|configs| {
                    configs
                        .filter(|c| {
                            c.min_sample_rate().0 <= 48_000 && c.max_sample_rate().0 >= 48_000
                        })
                        .find(|c| c.sample_format() == cpal::SampleFormat::F32)
                        .or_else(|| {
                            device
                                .supported_input_configs()
                                .ok()?
                                .find(|c| {
                                    c.min_sample_rate().0 <= 48_000
                                        && c.max_sample_rate().0 >= 48_000
                                })
                        })
                        .map(|c| c.with_sample_rate(cpal::SampleRate(48_000)))
                })
                .or_else(|| device.default_input_config().ok());
            let Some(in_cfg) = in_cfg_opt else {
                if let Ok(mut g) = GATE_STATUS.get_or_init(|| Mutex::new(GateStatus::default())).lock() {
                    g.error = Some("Could not read microphone format".into());
                }
                while AUDIO_STREAM_GEN.load(Ordering::SeqCst) == gen {
                    std::thread::sleep(Duration::from_millis(250));
                }
                continue;
            };

            let dev_name = device.name().unwrap_or_else(|_| "unknown".into());
            let sr = in_cfg.sample_rate().0;
            let channels = in_cfg.channels().max(1) as usize;
            eprintln!(
                "[audio/mic] opened '{dev_name}' ({sr}Hz, {channels}ch, {:?}) -> RT ringbuffer -> 48kHz DSP thread",
                in_cfg.sample_format()
            );
            // DSP thread always produces 48 kHz mono (after single-pass rubato resample if needed),
            // so AEC3, DPDFNet, neural VAD, LiveKit, and Hear-Yourself loopback all run natively at 48 kHz.

            // Lock-free SPSC ring buffer (~200ms capacity) decouples RT cpal callback from heavy DSP/ONNX.
            let ring_cap = ((sr as usize) / 5).max(8192);
            let (mut producer, mut consumer) = rtrb::RingBuffer::<f32>::new(ring_cap);
            let dsp_stop = Arc::new(AtomicBool::new(false));
            let dsp_stop_worker = dsp_stop.clone();
            let dsp_wake = Arc::new(OnceLock::<std::thread::Thread>::new());
            let dsp_wake_worker = dsp_wake.clone();
            let in_chunk_len: usize = if sr == 48_000 {
                480
            } else {
                ((sr as usize) / 100).max(80)
            };
            let wake_batch_len: usize = in_chunk_len * 2; // 20ms batch (= 1 Opus frame)

            let dsp_thread = std::thread::Builder::new()
                .name("forma-mic-dsp".into())
                .spawn(move || {
                    let _ = dsp_wake_worker.set(std::thread::current());
                    let mut dsp = DspProcessor::new(48_000.0);
                    let mut resampler: Option<SincFixedIn<f32>> = if sr != 48_000 {
                        let params = SincInterpolationParameters {
                            sinc_len: 64,
                            f_cutoff: 0.95,
                            interpolation: SincInterpolationType::Linear,
                            oversampling_factor: 64,
                            window: WindowFunction::BlackmanHarris2,
                        };
                        SincFixedIn::<f32>::new(
                            48_000.0 / sr.max(8_000) as f64,
                            2.0,
                            params,
                            in_chunk_len,
                            1,
                        )
                        .ok()
                    } else {
                        None
                    };
                    let mut raw_acc = Vec::<f32>::with_capacity(wake_batch_len * 2);
                    let mut work_48k = Vec::<f32>::with_capacity(960);
                    let mut rtc_batch = Vec::<f32>::with_capacity(960);
                    let mut dtx_tail_frames: u8 = 0;

                    while !dsp_stop_worker.load(Ordering::Relaxed) {
                        let muted_idle = (MIC_MUTED.load(Ordering::Relaxed)
                            || MIC_DEAFENED.load(Ordering::Relaxed))
                            && !HEAR_YOURSELF.load(Ordering::Relaxed)
                            && !MIC_MONITOR_ACTIVE.load(Ordering::Relaxed)
                            && !CALIBRATION_ACTIVE.load(Ordering::Relaxed)
                            && !ACTIVITY_PITCH_ACTIVE.load(Ordering::Relaxed);
                        let avail = consumer.slots();
                        if muted_idle {
                            if avail > 0 {
                                if let Ok(chunk) = consumer.read_chunk(avail) {
                                    chunk.commit_all();
                                }
                            }
                            raw_acc.clear();
                            rtc_batch.clear();
                            dtx_tail_frames = 0;
                            MIC_RMS_BITS.store(0, Ordering::Relaxed);
                            std::thread::sleep(Duration::from_millis(200));
                            continue;
                        }
                        if avail + raw_acc.len() < wake_batch_len {
                            std::thread::park_timeout(Duration::from_millis(50));
                            continue;
                        }
                        if avail > 0 {
                            if let Ok(chunk) = consumer.read_chunk(avail.min(wake_batch_len * 2)) {
                                let (a, b) = chunk.as_slices();
                                raw_acc.extend_from_slice(a);
                                raw_acc.extend_from_slice(b);
                                chunk.commit_all();
                            }
                        }
                        while raw_acc.len() >= in_chunk_len {
                            work_48k.clear();
                            if let Some(ref mut rs) = resampler {
                                let frame: Vec<f32> = raw_acc.drain(..in_chunk_len).collect();
                                if let Ok(out) = rs.process(&[frame], None) {
                                    if let Some(ch0) = out.first() {
                                        work_48k.extend_from_slice(ch0);
                                    }
                                }
                            } else {
                                work_48k.extend(raw_acc.drain(..in_chunk_len));
                            }
                            if work_48k.is_empty() {
                                continue;
                            }
                            let muted_idle = (MIC_MUTED.load(Ordering::Relaxed)
                                || MIC_DEAFENED.load(Ordering::Relaxed))
                                && !HEAR_YOURSELF.load(Ordering::Relaxed)
                                && !MIC_MONITOR_ACTIVE.load(Ordering::Relaxed)
                                && !CALIBRATION_ACTIVE.load(Ordering::Relaxed)
                                && !ACTIVITY_PITCH_ACTIVE.load(Ordering::Relaxed);
                            if muted_idle {
                                MIC_RMS_BITS.store(0, Ordering::Relaxed);
                                rtc_batch.clear();
                                dtx_tail_frames = 0;
                                continue;
                            }
                            feed_activity_pitch(&work_48k, 48_000.0);
                            let cur = load_settings_snapshot();
                            let (status, rms) = dsp.process_block(&mut work_48k, &cur);
                            MIC_RMS_BITS.store(rms.to_bits(), Ordering::Relaxed);
                            if let Ok(mut g) = GATE_STATUS
                                .get_or_init(|| Mutex::new(GateStatus::default()))
                                .try_lock()
                            {
                                *g = status;
                            }
                            if HEAR_YOURSELF.load(Ordering::Relaxed) {
                                crate::sounds::push_remote_audio("__hear_yourself__", &work_48k);
                            }
                            let can_tx = REMOTE_LISTENERS_PRESENT.load(Ordering::Relaxed)
                                && !MIC_MUTED.load(Ordering::Relaxed)
                                && !MIC_DEAFENED.load(Ordering::Relaxed)
                                && !VOICE_SETTINGS_HOLD.load(Ordering::Relaxed)
                                && !is_singing_hold();
                            if can_tx {
                                if rms > 1e-6 {
                                    dtx_tail_frames = 12;
                                    rtc_batch.extend_from_slice(&work_48k);
                                } else if dtx_tail_frames > 0 {
                                    dtx_tail_frames -= 1;
                                    rtc_batch.extend_from_slice(&work_48k);
                                } else {
                                    rtc_batch.clear();
                                }
                                if rtc_batch.len() >= 960 {
                                    crate::lobby_rtc::feed_mic_pcm_f32(&rtc_batch[..960], 48_000);
                                    rtc_batch.drain(..960);
                                }
                            } else {
                                rtc_batch.clear();
                                dtx_tail_frames = 0;
                            }
                        }
                    }
                })
                .ok();

            let err_fn = |err| eprintln!("[cpal] input stream error: {err}");
            let inv_ch = 1.0f32 / channels as f32;
            let wake_cb = dsp_wake.clone();
            let pending_cb = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let maybe_wake_dsp = move |pushed: usize| {
                let queued = pending_cb.fetch_add(pushed, Ordering::Relaxed) + pushed;
                if queued >= wake_batch_len {
                    pending_cb.store(0, Ordering::Relaxed);
                    let muted_idle = (MIC_MUTED.load(Ordering::Relaxed)
                        || MIC_DEAFENED.load(Ordering::Relaxed))
                        && !HEAR_YOURSELF.load(Ordering::Relaxed)
                        && !MIC_MONITOR_ACTIVE.load(Ordering::Relaxed)
                        && !CALIBRATION_ACTIVE.load(Ordering::Relaxed);
                    if !muted_idle {
                        if let Some(th) = wake_cb.get() {
                            th.unpark();
                        }
                    }
                }
            };

            // Real-time audio callback: zero heap allocations, zero mutex locks, zero blocking.
            let stream_res = match in_cfg.sample_format() {
                cpal::SampleFormat::F32 => device.build_input_stream(
                    &in_cfg.into(),
                    move |data: &[f32], _| {
                        let mut pushed = 0usize;
                        for frame in data.chunks(channels) {
                            let avg: f32 = frame.iter().sum::<f32>() * inv_ch;
                            let _ = producer.push(avg);
                            pushed += 1;
                        }
                        maybe_wake_dsp(pushed);
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::I16 => device.build_input_stream(
                    &in_cfg.into(),
                    move |data: &[i16], _| {
                        let mut pushed = 0usize;
                        for frame in data.chunks(channels) {
                            let sum: f32 = frame.iter().map(|&s| s as f32 / 32768.0).sum();
                            let _ = producer.push(sum * inv_ch);
                            pushed += 1;
                        }
                        maybe_wake_dsp(pushed);
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::I32 => device.build_input_stream(
                    &in_cfg.into(),
                    move |data: &[i32], _| {
                        let mut pushed = 0usize;
                        for frame in data.chunks(channels) {
                            let sum: f32 = frame.iter().map(|&s| s as f32 / 2147483648.0).sum();
                            let _ = producer.push(sum * inv_ch);
                            pushed += 1;
                        }
                        maybe_wake_dsp(pushed);
                    },
                    err_fn,
                    None,
                ),
                cpal::SampleFormat::U16 => device.build_input_stream(
                    &in_cfg.into(),
                    move |data: &[u16], _| {
                        let mut pushed = 0usize;
                        for frame in data.chunks(channels) {
                            let sum: f32 =
                                frame.iter().map(|&s| (s as f32 / 32768.0) - 1.0).sum();
                            let _ = producer.push(sum * inv_ch);
                            pushed += 1;
                        }
                        maybe_wake_dsp(pushed);
                    },
                    err_fn,
                    None,
                ),
                _ => {
                    dsp_stop.store(true, Ordering::Relaxed);
                    if let Some(th) = dsp_wake.get() {
                        th.unpark();
                    }
                    if let Some(h) = dsp_thread {
                        let _ = h.join();
                    }
                    while AUDIO_STREAM_GEN.load(Ordering::SeqCst) == gen {
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    continue;
                }
            };

            let _in_stream = match stream_res {
                Ok(s) => {
                    let _ = s.play();
                    Some(s)
                }
                Err(e) => {
                    if let Ok(mut g) = GATE_STATUS.get_or_init(|| Mutex::new(GateStatus::default())).lock() {
                        g.error = Some(format!("Mic stream failed: {e}"));
                    }
                    None
                }
            };

            while AUDIO_STREAM_GEN.load(Ordering::SeqCst) == gen && mic_is_needed() {
                let (lock, cvar) = mic_wake();
                let g = lock.lock().unwrap_or_else(|e| e.into_inner());
                let _ = cvar.wait_timeout(g, Duration::from_secs(2));
            }
            drop(_in_stream);
            dsp_stop.store(true, Ordering::Relaxed);
            if let Some(th) = dsp_wake.get() {
                th.unpark();
            }
            if let Some(h) = dsp_thread {
                let _ = h.join();
            }
        }
    });
}

pub fn load_lobbies() -> Vec<LobbyEntry> {
    let mut out = Vec::new();
    let me = crate::seed_current_user();
    if let Some(val) = stack::fetch_lobby_panel() {
        let arr_opt = val
            .as_array()
            .or_else(|| val.get("lobbies").and_then(|v| v.as_array()))
            .or_else(|| val.get("active").and_then(|v| v.as_array()));
        if let Some(arr) = arr_opt {
            for (i, item) in arr.iter().enumerate() {
                let id = item
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(String::from)
                    .unwrap_or_else(|| format!("lobby-{i}"));
                if out.iter().any(|l: &LobbyEntry| l.id == id) {
                    continue;
                }
                let name = item
                    .get("name")
                    .or_else(|| item.get("title"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Voice Lounge")
                    .to_string();
                let owner_user_id = item
                    .get("owner_user_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let host_name = item
                    .get("owner_name")
                    .or_else(|| item.pointer("/host/display_name"))
                    .or_else(|| item.pointer("/host/username"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Host")
                    .to_string();
                let mut roster = Vec::new();
                if let Some(arr) = item
                    .get("roster")
                    .or_else(|| item.get("participants"))
                    .or_else(|| item.get("members"))
                    .and_then(|v| v.as_array())
                {
                    for entry in arr {
                        let user_obj = entry.get("user").unwrap_or(entry);
                        let uid = user_obj
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let username = user_obj
                            .get("username")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&uid)
                            .to_string();
                        if uid.is_empty() && username.is_empty() {
                            continue;
                        }
                        let uname = user_obj
                            .get("display_name")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(&username)
                            .to_string();
                        let is_self = uid == me.id
                            || username.eq_ignore_ascii_case(&me.username)
                            || uname.eq_ignore_ascii_case(&me.display_name);
                        let raw_av = user_obj
                            .get("avatar_url")
                            .or_else(|| user_obj.get("avatar"))
                            .and_then(|v| v.as_str());
                        let av = if is_self && !me.avatar_url.is_empty() {
                            me.avatar_url.clone()
                        } else {
                            crate::shell_data::resolve_avatar_url_for_user(raw_av, &uid, &username)
                        };
                        let muted = entry
                            .get("is_muted")
                            .or_else(|| entry.get("muted"))
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        let deafened = entry
                            .get("is_deafened")
                            .or_else(|| entry.get("deafened"))
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        roster.push(VoiceParticipant {
                            id: uid,
                            name: uname,
                            avatar_url: av,
                            muted,
                            deafened,
                            speaking: false,
                            is_self,
                        });
                    }
                }
                let member_count = item
                    .get("people")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize)
                    .unwrap_or(roster.len());
                let bring_back = item
                    .get("bring_back")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let mine = item
                    .get("mine")
                    .and_then(|v| v.as_bool())
                    .unwrap_or_else(|| !owner_user_id.is_empty() && owner_user_id == me.id);
                out.push(LobbyEntry {
                    id,
                    name,
                    host_name,
                    owner_user_id,
                    member_count,
                    bring_back,
                    mine,
                    is_live: member_count > 0,
                    roster,
                });
            }
        }
    }
    out
}

pub fn create_lobby(name: &str) -> LobbyEntry {
    let me = crate::seed_current_user();
    let trimmed = name.trim();
    if let Some(v) = stack::start_lobby(trimmed) {
        if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
            let server_name = v
                .get("name")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(if trimmed.is_empty() { "Lobby" } else { trimmed });
            return LobbyEntry {
                id: id.to_string(),
                name: server_name.to_string(),
                host_name: me.display_name,
                owner_user_id: me.id,
                member_count: 1,
                bring_back: true,
                mine: true,
                is_live: true,
                roster: Vec::new(),
            };
        }
    }
    let fallback = if trimmed.is_empty() {
        format!("{}'s lobby", me.display_name)
    } else {
        trimmed.to_string()
    };
    LobbyEntry {
        id: format!("local-{}", fallback.to_ascii_lowercase().replace(' ', "-")),
        name: fallback,
        host_name: me.display_name,
        owner_user_id: me.id,
        member_count: 1,
        bring_back: true,
        mine: true,
        is_live: true,
        roster: Vec::new(),
    }
}

#[allow(dead_code)]
pub fn seed_lobby_participants(muted: bool, deafened: bool) -> Vec<VoiceParticipant> {
    let me = crate::seed_current_user();
    let rms = current_mic_level();
    vec![
        VoiceParticipant {
            id: me.id,
            name: me.display_name,
            avatar_url: me.avatar_url,
            muted,
            deafened,
            speaking: !muted && !deafened && (rms > 0.02 || cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some()),
            is_self: true,
        },
        VoiceParticipant {
            id: "USR-bobx".into(),
            name: "bobx".into(),
            avatar_url: "avatar://bobx".into(),
            muted: false,
            deafened: false,
            speaking: true,
            is_self: false,
        },
        VoiceParticipant {
            id: "USR-sally".into(),
            name: "Sallyballz56".into(),
            avatar_url: "avatar://Sallyballz56".into(),
            muted: true,
            deafened: false,
            speaking: false,
            is_self: false,
        },
    ]
}

/// Push a fresh 640x360 RGBA8 frame to the GPU `lobby-video-surface` `Canvas`!
pub fn render_lobby_video_frame() {
    let w = crate::lobby_rtc::STAGE_W;
    let h = crate::lobby_rtc::STAGE_H;
    let tick = VIDEO_TICK.fetch_add(1, Ordering::Relaxed);
    let snap = crate::lobby_rtc::snapshot();
    // Don't overwrite live decoded remote LiveKit video frames (TV / remote screen / remote cam)
    if snap.video_frames_recv > 0 && !snap.go_live && !snap.screen_on && !snap.camera_on && !snap.studio_open {
        return;
    }
    let screen_on = snap.screen_on || STREAM_SCREEN.load(Ordering::Relaxed);
    let camera_on = snap.camera_on || STREAM_VIDEO.load(Ordering::Relaxed);
    let is_studio = snap.go_live || snap.studio_open;
    let scene_name = snap
        .studio_scenes
        .get(snap.studio_active_scene_idx)
        .map(|s| s.name.as_str())
        .unwrap_or(snap.go_live_scene.as_str());
    let px = crate::lobby_rtc::render_outgoing_video_frame(
        w,
        h,
        tick,
        screen_on || (is_studio && scene_name == "Screen"),
        is_studio,
        scene_name,
    );
    let _ = camera_on;
    update_canvas_rgba("lobby-video-surface", w, h, px);
}

/// Custom Forma component hosting the live GPU `Canvas` surface inside `LobbyPane.forma` & Stream Studio.
pub struct LobbyVideoSurfaceProps {}

pub struct LobbyVideoSurface;

impl LobbyVideoSurface {
    pub fn mount_into(parent: NodeId, props: LobbyVideoSurfaceProps) -> NodeId {
        let wrap = Self::mount(props);
        with_ui(|ui| ui.append_child(parent, wrap));
        wrap
    }

    pub fn mount(_props: LobbyVideoSurfaceProps) -> NodeId {
        render_lobby_video_frame();
        if !with_ui(|ui| ui.has_rule("LobbyVideoSurface::box")) {
            with_ui(|ui| {
                ui.register_sheet(StyleSheet {
                    rules: vec![
                        StyleRule {
                            class: "LobbyVideoSurface::box",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Fill),
                                radius: Some(Corners::all(6.0)),
                                overflow: Some(Overflow::Clip),
                                bg: Some(forma_core::Color::rgb(0, 0, 0)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![forma_core::VariantBlock {
                                name: "fullscreen",
                                patch: StylePatch {
                                    radius: Some(Corners::all(0.0)),
                                    ..Default::default()
                                },
                            }],
                        },
                        StyleRule {
                            class: "LobbyVideoSurface::canvas",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Fill),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                    ],
                });
            });
        }
        let wrap = el_col();
        let canvas = el_canvas(
            "lobby-video-surface",
            crate::lobby_rtc::STAGE_W,
            crate::lobby_rtc::STAGE_H,
        );
        with_ui(|ui| {
            ui.add_class(wrap, "LobbyVideoSurface::box");
            ui.add_class(canvas, "LobbyVideoSurface::canvas");
            ui.append_child(wrap, canvas);
        });
        wrap
    }
}


/// Computes the exact web `.lobby-stage` height (`apps/tawks/src/app.css:140` + `stage-room.ts`):
/// 16:9 of available stage width, clamped between `220px` and the remaining viewport height below
/// the top ticker/tabbar/lobby card so the video fills ultrawide/4K screens cleanly and shrinks on small screens.
pub fn stage_height_for_viewport(vw: f32, vh: f32, show_userlist: bool, fullscreen: bool) -> f32 {
    if fullscreen {
        // True fullscreen overlay: fill entire display height above the 46px bottom player control bar.
        return (vh - 46.0).max(240.0).round();
    }
    let is_mobile = vw < forma_core::MOBILE_BREAKPOINT_PX;
    let chrome_w = if is_mobile {
        24.0
    } else {
        68.0 + 272.0 + if show_userlist { 280.0 } else { 0.0 } + 32.0
    };
    let stage_w = (vw - chrome_w).max(320.0);
    let h_16_9 = stage_w * 9.0 / 16.0;
    let top_chrome = 36.0 + 52.0 + 210.0 + 80.0;
    let stage_room = (vh - top_chrome).max(260.0);
    h_16_9.clamp(220.0, stage_room).round()
}

/// Responsive 16:9 stage wrapper that tracks viewport resizes, Userlist toggle, and Fullscreen toggle.
pub struct LobbyStageVideoProps {
    pub show_userlist: forma_core::Prop<bool>,
    pub fullscreen: forma_core::Prop<bool>,
}

pub struct LobbyStageVideo;

impl LobbyStageVideo {
    #[allow(dead_code)]
    pub fn mount(props: LobbyStageVideoProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: LobbyStageVideoProps) -> NodeId {
        let wrap = LobbyVideoSurface::mount(LobbyVideoSurfaceProps {});
        with_ui(|ui| ui.append_child(parent, wrap));

        let vp_sig = forma_core::create_signal(forma_core::viewport_size());
        let alive = std::rc::Rc::new(std::cell::Cell::new(true));
        let alive_cb = alive.clone();
        forma_core::on_viewport_resize(move |w, h| {
            if alive_cb.get() && vp_sig.is_alive() {
                vp_sig.set((w, h));
            }
        });
        let alive_eff = alive.clone();
        let alive_cleanup = alive;
        forma_core::on_cleanup(move || {
            alive_cleanup.set(false);
        });

        let ul_sig = props.show_userlist;
        let fs_sig = props.fullscreen;
        forma_core::create_effect(move || {
            if !alive_eff.get() {
                return;
            }
            let Some((vw, vh)) = vp_sig.try_get() else {
                return;
            };
            let ul = ul_sig.get();
            let fs = fs_sig.get();
            let h = stage_height_for_viewport(vw, vh, ul, fs);
            with_ui(|ui| {
                ui.set_variant(wrap, "fullscreen", fs);
                ui.set_h_px(wrap, h);
            });
        });
        wrap
    }
}


/// Interactive video player volume control matching `@tawks/ui/player`'s `PlayerVolume`:
/// mute toggle button (remembers last heard volume) + draggable/clickable 0..200% slider + readout.
#[derive(Clone)]
pub struct PlayerVolumeSliderProps {
    pub volume_key: forma_core::Prop<String>,
    pub muted: forma_core::Signal<bool>,
    pub vol_rev: forma_core::Signal<u64>,
}

pub struct PlayerVolumeSlider;

impl PlayerVolumeSlider {
    pub fn mount_into(parent: NodeId, props: PlayerVolumeSliderProps) -> NodeId {
        let root = Self::mount(props);
        with_ui(|ui| ui.append_child(parent, root));
        root
    }

    pub fn mount(props: PlayerVolumeSliderProps) -> NodeId {
        if !with_ui(|ui| ui.has_rule("pvol::wrap")) {
            with_ui(|ui| {
                ui.register_sheet(StyleSheet {
                    rules: vec![
                        StyleRule {
                            class: "pvol::wrap",
                            base: StylePatch {
                                gap: Some(6.0),
                                align: Some(forma_core::Align::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvol::mute_btn",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(28.0)),
                                h: Some(forma_core::Size::Px(28.0)),
                                radius: Some(Corners::all(6.0)),
                                align: Some(forma_core::Align::Center),
                                justify: Some(forma_core::Justify::Center),
                                ..Default::default()
                            },
                            hover: Some(StylePatch {
                                bg: Some(forma_core::Color::rgba(255, 255, 255, 24)),
                                ..Default::default()
                            }),
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvol::ico",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(15.0)),
                                h: Some(forma_core::Size::Px(15.0)),
                                color: Some(forma_core::Color::rgb(228, 228, 231)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![forma_core::VariantBlock {
                                name: "muted",
                                patch: StylePatch {
                                    color: Some(forma_core::Color::rgb(248, 113, 113)),
                                    ..Default::default()
                                },
                            }],
                        },
                        StyleRule {
                            class: "pvol::hit",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(96.0)),
                                h: Some(forma_core::Size::Px(24.0)),
                                align: Some(forma_core::Align::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvol::stack",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Px(20.0)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvol::layer",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Fill),
                                align: Some(forma_core::Align::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvol::knob_layer",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Fill),
                                pad: Some(forma_core::Edges::trbl(0.0, 20.0, 0.0, 0.0)),
                                align: Some(forma_core::Align::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvol::track",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Px(8.0)),
                                pad: Some(forma_core::Edges::trbl(0.0, 20.0, 0.0, 0.0)),
                                radius: Some(Corners::all(999.0)),
                                bg: Some(forma_core::Color::rgba(255, 255, 255, 52)),
                                overflow: Some(Overflow::Clip),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvol::fill",
                            base: StylePatch {
                                h: Some(forma_core::Size::Fill),
                                radius: Some(Corners::new(999.0, 0.0, 0.0, 999.0)),
                                bg: Some(forma_core::Color::rgb(57, 255, 20)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvol::fill_cap",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(10.0)),
                                h: Some(forma_core::Size::Fill),
                                bg: Some(forma_core::Color::rgb(57, 255, 20)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvol::knob",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(20.0)),
                                h: Some(forma_core::Size::Px(20.0)),
                                radius: Some(Corners::all(999.0)),
                                bg: Some(forma_core::Color::rgb(13, 13, 13)),
                                border_color: Some(forma_core::Color::rgb(57, 255, 20)),
                                border_width: Some(2.0),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvol::pct",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(34.0)),
                                font_size: Some(11.0),
                                color: Some(forma_core::Color::rgb(161, 161, 170)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                    ],
                });
            });
        }

        let key_prop = props.volume_key;
        let muted_sig = props.muted;
        let rev_sig = props.vol_rev;
        let last_heard = std::rc::Rc::new(std::cell::Cell::new(100u32));
        let dragging = std::rc::Rc::new(std::cell::Cell::new(false));

        let wrap = forma_core::el_row();
        let mute_btn = forma_core::el_row();
        let ico_on = forma_core::el_icon("volume-2");
        let ico_off = forma_core::el_icon("volume-x");
        let hit = forma_core::el_row();
        let stack = forma_core::el_stack();
        let track_layer = forma_core::el_row();
        let track = forma_core::el_row();
        let fill = el_col();
        let fill_cap = el_col();
        let knob_layer = forma_core::el_row();
        let knob_spacer = el_col();
        let knob = el_col();
        let pct_txt = forma_core::el_text("100%");

        let key_mute = key_prop.clone();
        let last_mute = last_heard.clone();
        let key_drag = key_prop.clone();
        let last_drag = last_heard.clone();

        with_ui(|ui| {
            ui.add_class(wrap, "pvol::wrap");
            ui.add_class(mute_btn, "pvol::mute_btn");
            ui.add_class(ico_on, "pvol::ico");
            ui.add_class(ico_off, "pvol::ico");
            ui.set_variant(ico_off, "muted", true);
            ui.add_class(hit, "pvol::hit");
            ui.add_class(stack, "pvol::stack");
            ui.add_class(track_layer, "pvol::layer");
            ui.add_class(track, "pvol::track");
            ui.add_class(fill, "pvol::fill");
            ui.add_class(fill_cap, "pvol::fill_cap");
            ui.add_class(knob_layer, "pvol::knob_layer");
            ui.add_class(knob, "pvol::knob");
            ui.add_class(pct_txt, "pvol::pct");

            ui.set_on_press(mute_btn, move || {
                let k = key_mute.get();
                let cur = crate::lobby_rtc::get_user_volume(&k);
                let next = if cur > 0 {
                    last_mute.set(cur);
                    0
                } else {
                    last_mute.get().max(10)
                };
                muted_sig.set(next == 0);
                if k == "tv" || k == "stage" {
                    crate::lobby_rtc::set_user_volume("tv", next);
                    crate::lobby_rtc::set_user_volume("stage", next);
                } else {
                    crate::lobby_rtc::set_user_volume(&k, next);
                }
                rev_sig.update(|r| *r = r.wrapping_add(1));
            });

            ui.set_on_pointer(hit, move |kind, lx, _ly| {
                match kind {
                    forma_core::PointerEventKind::Down => dragging.set(true),
                    forma_core::PointerEventKind::Up => {
                        dragging.set(false);
                        return;
                    }
                    forma_core::PointerEventKind::Move => {
                        if !dragging.get() {
                            return;
                        }
                    }
                }
                let w = with_ui(|u| u.nodes.get(hit).map(|n| n.rect.w).unwrap_or(96.0)).max(22.0);
                let frac = ((lx - 10.0) / (w - 20.0).max(1.0)).clamp(0.0, 1.0);
                // Step by 5% across 0..=200% (exact parity with web `tv-bar.svelte`)
                let next = (((frac * 200.0) / 5.0).round() as u32 * 5).min(200);
                if next > 0 {
                    last_drag.set(next);
                }
                let k = key_drag.get();
                muted_sig.set(next == 0);
                if k == "tv" || k == "stage" {
                    crate::lobby_rtc::set_user_volume("tv", next);
                    crate::lobby_rtc::set_user_volume("stage", next);
                } else {
                    crate::lobby_rtc::set_user_volume(&k, next);
                }
                rev_sig.update(|r| *r = r.wrapping_add(1));
            });

            ui.append_child(track, fill);
            ui.append_child(track, fill_cap);
            ui.append_child(track_layer, track);
            ui.append_child(knob_layer, knob_spacer);
            ui.append_child(knob_layer, knob);
            ui.append_child(stack, track_layer);
            ui.append_child(stack, knob_layer);
            ui.append_child(hit, stack);
            ui.append_child(wrap, mute_btn);
            ui.append_child(wrap, hit);
        });

        forma_core::create_effect(move || {
            let _rev = rev_sig.get();
            let is_muted_flag = muted_sig.get();
            let k = key_prop.get();
            let raw = crate::lobby_rtc::get_user_volume(&k);
            let vol = if is_muted_flag && raw == 0 { 0 } else { raw };
            let pct = ((vol as f32 / 200.0) * 100.0).clamp(0.0, 100.0);
            with_ui(|ui| {
                ui.detach_children(mute_btn);
                ui.append_child(mute_btn, if vol == 0 { ico_off } else { ico_on });
                ui.set_w_pct(fill, pct);
                ui.set_w_pct(knob_spacer, pct);
                ui.set_text(pct_txt, format!("{vol}%"));
            });
        });

        wrap
    }
}

/// Exact Web parity `PersonVolume` (`apps/tawks/src/lib/components/voice-control/person-volume.svelte`):
/// 32x32 icon/avatar + title + "Stream/Voice volume, just for you" + right-aligned tabular `%`,
/// mute/unmute icon button + full-width draggable 0..=200% (step 5%) slider,
/// and "Reset to 100%" ghost button whenever volume != 100%.
#[derive(Clone)]
pub struct PersonVolumeCardProps {
    pub volume_key: forma_core::Prop<String>,
    pub name: forma_core::Prop<String>,
    pub avatar_url: forma_core::Prop<String>,
    pub stream: forma_core::Prop<bool>,
    pub vol_rev: forma_core::Signal<u64>,
}

pub struct PersonVolumeCard;

impl PersonVolumeCard {
    pub fn mount_into(parent: NodeId, props: PersonVolumeCardProps) -> NodeId {
        let root = Self::mount(props);
        with_ui(|ui| ui.append_child(parent, root));
        root
    }

    pub fn mount(props: PersonVolumeCardProps) -> NodeId {
        if !with_ui(|ui| ui.has_rule("pvcard::root")) {
            with_ui(|ui| {
                ui.register_sheet(StyleSheet {
                    rules: vec![
                        StyleRule {
                            class: "pvcard::root",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                gap: Some(12.0),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::head",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                gap: Some(10.0),
                                align: Some(forma_core::Align::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::icon_box",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(32.0)),
                                h: Some(forma_core::Size::Px(32.0)),
                                radius: Some(Corners::all(6.0)),
                                bg: Some(forma_core::Color::rgb(39, 39, 42)),
                                align: Some(forma_core::Align::Center),
                                justify: Some(forma_core::Justify::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::avatar",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(32.0)),
                                h: Some(forma_core::Size::Px(32.0)),
                                radius: Some(Corners::all(6.0)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::head_ico",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(16.0)),
                                h: Some(forma_core::Size::Px(16.0)),
                                color: Some(forma_core::Color::rgb(161, 161, 170)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::meta",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                gap: Some(1.0),
                                overflow: Some(Overflow::Clip),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::name",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                font_size: Some(14.0),
                                font_weight: Some(500),
                                color: Some(forma_core::Color::rgb(250, 250, 250)),
                                overflow: Some(Overflow::Clip),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::sub",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                font_size: Some(12.0),
                                color: Some(forma_core::Color::rgb(161, 161, 170)),
                                overflow: Some(Overflow::Clip),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::pct",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(44.0)),
                                font_size: Some(13.5),
                                justify: Some(forma_core::Justify::End),
                                color: Some(forma_core::Color::rgb(161, 161, 170)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::slider_row",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                gap: Some(8.0),
                                align: Some(forma_core::Align::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::mute_btn",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(32.0)),
                                h: Some(forma_core::Size::Px(32.0)),
                                radius: Some(Corners::all(6.0)),
                                align: Some(forma_core::Align::Center),
                                justify: Some(forma_core::Justify::Center),
                                ..Default::default()
                            },
                            hover: Some(StylePatch {
                                bg: Some(forma_core::Color::rgba(255, 255, 255, 22)),
                                ..Default::default()
                            }),
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::mute_ico",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(16.0)),
                                h: Some(forma_core::Size::Px(16.0)),
                                color: Some(forma_core::Color::rgb(228, 228, 231)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::hit",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Px(24.0)),
                                align: Some(forma_core::Align::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::stack",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Px(16.0)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::layer",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Fill),
                                align: Some(forma_core::Align::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::knob_layer",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Fill),
                                pad: Some(forma_core::Edges::trbl(0.0, 14.0, 0.0, 0.0)),
                                align: Some(forma_core::Align::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::track",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                h: Some(forma_core::Size::Px(5.0)),
                                pad: Some(forma_core::Edges::trbl(0.0, 14.0, 0.0, 0.0)),
                                radius: Some(Corners::all(999.0)),
                                bg: Some(forma_core::Color::rgba(255, 255, 255, 38)),
                                overflow: Some(Overflow::Clip),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::fill",
                            base: StylePatch {
                                h: Some(forma_core::Size::Fill),
                                radius: Some(Corners::new(999.0, 0.0, 0.0, 999.0)),
                                bg: Some(forma_core::Color::rgb(57, 255, 20)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::fill_cap",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(7.0)),
                                h: Some(forma_core::Size::Fill),
                                bg: Some(forma_core::Color::rgb(57, 255, 20)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::knob",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(14.0)),
                                h: Some(forma_core::Size::Px(14.0)),
                                radius: Some(Corners::all(999.0)),
                                bg: Some(forma_core::Color::rgb(250, 250, 250)),
                                border_width: Some(1.5),
                                border_color: Some(forma_core::Color::rgb(57, 255, 20)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::reset_host",
                            base: StylePatch {
                                w: Some(forma_core::Size::Fill),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::reset_btn",
                            base: StylePatch {
                                h: Some(forma_core::Size::Px(28.0)),
                                pad: Some(forma_core::Edges::xy(0.0, 10.0)),
                                gap: Some(6.0),
                                radius: Some(Corners::all(6.0)),
                                align: Some(forma_core::Align::Center),
                                ..Default::default()
                            },
                            hover: Some(StylePatch {
                                bg: Some(forma_core::Color::rgba(255, 255, 255, 18)),
                                ..Default::default()
                            }),
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::reset_ico",
                            base: StylePatch {
                                w: Some(forma_core::Size::Px(13.0)),
                                h: Some(forma_core::Size::Px(13.0)),
                                color: Some(forma_core::Color::rgb(161, 161, 170)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "pvcard::reset_txt",
                            base: StylePatch {
                                font_size: Some(12.5),
                                color: Some(forma_core::Color::rgb(161, 161, 170)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                    ],
                });
            });
        }

        let apply_vol = |k: &str, next: u32, rev_sig: forma_core::Signal<u64>| {
            if k == "tv" || k == "stage" {
                crate::lobby_rtc::set_user_volume("tv", next);
                crate::lobby_rtc::set_user_volume("stage", next);
            } else {
                crate::lobby_rtc::set_user_volume(k, next);
            }
            rev_sig.update(|r| *r = r.wrapping_add(1));
        };

        let key_prop = props.volume_key;
        let name_val = props.name.get();
        let avatar_val = props.avatar_url.get();
        let is_stream = props.stream.get();
        let rev_sig = props.vol_rev;
        let last_heard = std::rc::Rc::new(std::cell::Cell::new(100u32));
        let dragging = std::rc::Rc::new(std::cell::Cell::new(false));

        let root = el_col();
        let head = forma_core::el_row();
        let meta = el_col();
        let name_txt = forma_core::el_text(name_val);
        let sub_txt = forma_core::el_text(if is_stream {
            "Stream volume, just for you"
        } else {
            "Voice volume, just for you"
        });
        let pct_txt = forma_core::el_text("100%");

        let slider_row = forma_core::el_row();
        let mute_btn = forma_core::el_row();
        let ico_x = forma_core::el_icon("volume-x");
        let ico_1 = forma_core::el_icon("volume-1");
        let ico_2 = forma_core::el_icon("volume-2");
        let hit = forma_core::el_row();
        let stack = forma_core::el_stack();
        let track_layer = forma_core::el_row();
        let track = forma_core::el_row();
        let fill = el_col();
        let fill_cap = el_col();
        let knob_layer = forma_core::el_row();
        let knob_spacer = el_col();
        let knob = el_col();

        let reset_host = forma_core::el_row();
        let reset_btn = forma_core::el_row();
        let reset_ico = forma_core::el_icon("rotate-ccw");
        let reset_txt = forma_core::el_text("Reset to 100%");

        let key_mute = key_prop.clone();
        let last_mute = last_heard.clone();
        let key_drag = key_prop.clone();
        let last_drag = last_heard.clone();
        let key_reset = key_prop.clone();

        with_ui(|ui| {
            ui.add_class(root, "pvcard::root");
            ui.add_class(head, "pvcard::head");
            if is_stream || avatar_val.is_empty() {
                let ibox = ui.mk_row();
                let hico = ui.create_node(forma_core::NodeKind::Icon("monitor-play".into()));
                ui.add_class(ibox, "pvcard::icon_box");
                ui.add_class(hico, "pvcard::head_ico");
                ui.append_child(ibox, hico);
                ui.append_child(head, ibox);
            } else {
                let av = ui.create_node(forma_core::NodeKind::Image(avatar_val));
                ui.add_class(av, "pvcard::avatar");
                ui.append_child(head, av);
            }
            ui.add_class(meta, "pvcard::meta");
            ui.add_class(name_txt, "pvcard::name");
            ui.add_class(sub_txt, "pvcard::sub");
            ui.add_class(pct_txt, "pvcard::pct");
            ui.append_child(meta, name_txt);
            ui.append_child(meta, sub_txt);
            ui.append_child(head, meta);
            ui.append_child(head, pct_txt);

            ui.add_class(slider_row, "pvcard::slider_row");
            ui.add_class(mute_btn, "pvcard::mute_btn");
            ui.add_class(ico_x, "pvcard::mute_ico");
            ui.add_class(ico_1, "pvcard::mute_ico");
            ui.add_class(ico_2, "pvcard::mute_ico");
            ui.add_class(hit, "pvcard::hit");
            ui.add_class(stack, "pvcard::stack");
            ui.add_class(track_layer, "pvcard::layer");
            ui.add_class(track, "pvcard::track");
            ui.add_class(fill, "pvcard::fill");
            ui.add_class(fill_cap, "pvcard::fill_cap");
            ui.add_class(knob_layer, "pvcard::knob_layer");
            ui.add_class(knob, "pvcard::knob");

            ui.add_class(reset_host, "pvcard::reset_host");
            ui.add_class(reset_btn, "pvcard::reset_btn");
            ui.add_class(reset_ico, "pvcard::reset_ico");
            ui.add_class(reset_txt, "pvcard::reset_txt");
            ui.append_child(reset_btn, reset_ico);
            ui.append_child(reset_btn, reset_txt);

            ui.set_on_press(mute_btn, move || {
                let k = key_mute.get();
                let cur = crate::lobby_rtc::get_user_volume(&k);
                let next = if cur > 0 {
                    last_mute.set(cur);
                    0
                } else {
                    let prev = last_mute.get();
                    if prev > 0 { prev } else { 100 }
                };
                apply_vol(&k, next, rev_sig);
            });

            ui.set_on_pointer(hit, move |kind, lx, _ly| {
                match kind {
                    forma_core::PointerEventKind::Down => dragging.set(true),
                    forma_core::PointerEventKind::Up => {
                        dragging.set(false);
                        return;
                    }
                    forma_core::PointerEventKind::Move => {
                        if !dragging.get() {
                            return;
                        }
                    }
                }
                let w = with_ui(|u| u.nodes.get(hit).map(|n| n.rect.w).unwrap_or(200.0)).max(15.0);
                let frac = ((lx - 7.0) / (w - 14.0).max(1.0)).clamp(0.0, 1.0);
                let next = (((frac * 200.0) / 5.0).round() as u32 * 5).min(200);
                if next > 0 {
                    last_drag.set(next);
                }
                let k = key_drag.get();
                apply_vol(&k, next, rev_sig);
            });

            ui.set_on_press(reset_btn, move || {
                let k = key_reset.get();
                apply_vol(&k, 100, rev_sig);
            });

            ui.append_child(track, fill);
            ui.append_child(track, fill_cap);
            ui.append_child(track_layer, track);
            ui.append_child(knob_layer, knob_spacer);
            ui.append_child(knob_layer, knob);
            ui.append_child(stack, track_layer);
            ui.append_child(stack, knob_layer);
            ui.append_child(hit, stack);
            ui.append_child(slider_row, mute_btn);
            ui.append_child(slider_row, hit);
            ui.append_child(root, head);
            ui.append_child(root, slider_row);
            ui.append_child(root, reset_host);
        });

        forma_core::create_effect(move || {
            let _rev = rev_sig.get();
            let k = key_prop.get();
            let vol = crate::lobby_rtc::get_user_volume(&k);
            let pct = ((vol as f32 / 200.0) * 100.0).clamp(0.0, 100.0);
            with_ui(|ui| {
                ui.detach_children(mute_btn);
                let ico = if vol == 0 {
                    ico_x
                } else if vol < 100 {
                    ico_1
                } else {
                    ico_2
                };
                ui.append_child(mute_btn, ico);
                ui.set_w_pct(fill, pct);
                ui.set_w_pct(knob_spacer, pct);
                ui.set_text(pct_txt, format!("{vol}%"));
                ui.detach_children(reset_host);
                if vol != 100 {
                    ui.append_child(reset_host, reset_btn);
                }
            });
        });

        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsp_detects_clipping_and_soft_limits_peaks() {
        let mut dsp = DspProcessor::new(48_000.0);
        let mut cfg = VoiceSettings::default();
        cfg.noise_suppression = "off".into();
        cfg.auto_sensitivity = false;
        cfg.threshold_db = -60.0;
        cfg.input_volume = 150.0;

        // Feed a hot 220 Hz sine wave (1.0 * 1.5 gain = 1.5 -> clipping!)
        let mut buf: Vec<f32> = (0..960)
            .map(|i| (2.0 * std::f32::consts::PI * 220.0 * i as f32 / 48_000.0).sin())
            .collect();
        let (st, rms) = dsp.process_block(&mut buf, &cfg);
        assert!(st.clipping, "expected clipping alert on hot input");
        assert!(st.open, "expected gate open on loud tone");
        assert!(rms > 0.05);
        let out_peak = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(
            out_peak <= 0.9801,
            "expected broadcast compressor + C1 limiter to stay <= 0.98, got {out_peak}"
        );
        assert!(cfg.auto_ducking);
        assert_eq!(cfg.voice_bitrate_kbps, 96);
    }

    #[test]
    fn dsp_rejects_piano_tone_and_passes_human_formant_speech() {
        let sr = 48_000.0f32;
        let mut cfg = VoiceSettings::default();
        cfg.noise_suppression = "enhanced".into();
        cfg.auto_sensitivity = false;
        cfg.threshold_db = -42.0;
        cfg.input_volume = 100.0;

        // 1. Sustained piano C4 + G4 chord (~261.6 Hz + 392.0 Hz + soft 2nd harmonic) at -30 dB
        let mut dsp_piano = DspProcessor::new(sr);
        let mut piano_open_frames = 0usize;
        for fi in 0..40 {
            let mut block: Vec<f32> = (0..480)
                .map(|i| {
                    let t = (fi * 480 + i) as f32 / sr;
                    let s = 0.72 * (2.0 * std::f32::consts::PI * 261.63 * t).sin()
                        + 0.24 * (2.0 * std::f32::consts::PI * 392.00 * t).sin()
                        + 0.08 * (2.0 * std::f32::consts::PI * 523.25 * t).sin();
                    s * 0.045 // ~-30 dB
                })
                .collect();
            let (st, _) = dsp_piano.process_block(&mut block, &cfg);
            if st.open {
                piano_open_frames += 1;
            }
        }
        assert_eq!(
            piano_open_frames, 0,
            "pure piano chord must be rejected by musical-tone discriminator, opened {piano_open_frames} frames"
        );

        // 2. Human speech vowel (/a/ at 135 Hz fundamental with F1=730Hz, F2=1090Hz, F3=2440Hz formants)
        let mut dsp_voice = DspProcessor::new(sr);
        let mut voice_open_frames = 0usize;
        let formants = [(730.0f32, 70.0f32, 1.0f32), (1090.0, 95.0, 0.75), (2440.0, 130.0, 0.35)];
        for fi in 0..35 {
            let mut block: Vec<f32> = (0..480)
                .map(|i| {
                    let t = (fi * 480 + i) as f32 / sr;
                    // Gentle natural speech pitch inflection (~135 -> 150 Hz)
                    let f0 = 135.0 + 12.0 * (2.0 * std::f32::consts::PI * 2.5 * t).sin();
                    let mut acc = 0.0f32;
                    for h in 1..=26 {
                        let fh = f0 * h as f32;
                        if fh > 5500.0 {
                            break;
                        }
                        let g = 1.0 / (h as f32).powf(1.05);
                        let mut fg = 0.15f32;
                        for &(fc, bw, amp) in &formants {
                            fg += amp / (1.0 + ((fh - fc) / bw).powi(2));
                        }
                        acc += g * fg * (2.0 * std::f32::consts::PI * fh * t + h as f32 * 0.6).sin();
                    }
                    acc * 0.08
                })
                .collect();
            let (st, _) = dsp_voice.process_block(&mut block, &cfg);
            if st.open {
                voice_open_frames += 1;
            }
        }
        assert!(
            voice_open_frames >= 10,
            "human multi-formant speech must still open voice gate cleanly, got only {voice_open_frames}/35 frames"
        );
    }

    #[test]
    fn dsp_detects_tv_background_and_passes_close_speech() {
        let sr = 48_000.0f32;
        let mut cfg = VoiceSettings::default();
        cfg.noise_suppression = "enhanced".into();
        cfg.auto_sensitivity = true;
        cfg.input_volume = 100.0;

        let mut dsp = DspProcessor::new(sr);
        // 1. Silent room (-78 dB) must report Quiet and never open
        for fi in 0..40 {
            let mut blk: Vec<f32> = (0..480)
                .map(|i| {
                    let t = (fi * 480 + i) as f32 / sr;
                    0.00012 * (2.0 * std::f32::consts::PI * 180.0 * t).sin()
                })
                .collect();
            let (st, _) = dsp.process_block(&mut blk, &cfg);
            assert!(!st.open);
        }
        assert_eq!(dsp.bg_kind, BackgroundNoiseKind::None);

        // 2. Dynamic far-field TV / movie background (-48..-41 dB varying broadband + dialogue-like bursts)
        let mut tv_open = 0usize;
        let mut tv_detected = 0usize;
        for fi in 0..160 {
            // Modulate scene volume dynamically (swells between -58 dB and -43 dB like a movie soundtrack/dialogue)
            let env = if (fi / 15) % 2 == 0 { 0.0065 } else { 0.0012 };
            let mut blk: Vec<f32> = (0..480)
                .map(|i| {
                    let n = (fi * 480 + i) as f32;
                    let t = n / sr;
                    let f0 = 140.0 + 30.0 * (2.0 * std::f32::consts::PI * 1.3 * t).sin();
                    // Distant muffled TV speech + room ambiance (weak highs, mid formants, low swell)
                    let v = 0.55 * (2.0 * std::f32::consts::PI * f0 * t).sin()
                        + 0.35 * (2.0 * std::f32::consts::PI * (f0 * 4.0) * t).sin()
                        + 0.25 * (2.0 * std::f32::consts::PI * (f0 * 7.0) * t).sin()
                        + 0.18 * (2.0 * std::f32::consts::PI * 1650.0 * t).sin();
                    v * env
                })
                .collect();
            let (st, _) = dsp.process_block(&mut blk, &cfg);
            if st.open {
                tv_open += 1;
            }
            if dsp.bg_kind != BackgroundNoiseKind::None {
                tv_detected += 1;
            }
        }
        assert_eq!(
            tv_open, 0,
            "far-field TV background must not open Enhanced+Auto gate, opened {tv_open}/160"
        );
        assert!(
            tv_detected >= 20,
            "DSP should detect active TV/background noise while rejecting it, detected only {tv_detected}/160"
        );

        // 3. Close-mic human speech immediately after TV detection must still open cleanly
        let formants = [(730.0f32, 70.0f32, 1.0f32), (1090.0, 95.0, 0.75), (2440.0, 130.0, 0.35)];
        let mut speech_open = 0usize;
        for fi in 0..35 {
            let mut blk: Vec<f32> = (0..480)
                .map(|i| {
                    let t = (fi * 480 + i) as f32 / sr;
                    let f0 = 135.0 + 12.0 * (2.0 * std::f32::consts::PI * 2.5 * t).sin();
                    let mut acc = 0.0f32;
                    for h in 1..=26 {
                        let fh = f0 * h as f32;
                        if fh > 5500.0 {
                            break;
                        }
                        let g = 1.0 / (h as f32).powf(1.05);
                        let mut fg = 0.15f32;
                        for &(fc, bw, amp) in &formants {
                            fg += amp / (1.0 + ((fh - fc) / bw).powi(2));
                        }
                        acc += g * fg * (2.0 * std::f32::consts::PI * fh * t + h as f32 * 0.6).sin();
                    }
                    acc * 0.09
                })
                .collect();
            let (st, _) = dsp.process_block(&mut blk, &cfg);
            if st.open {
                speech_open += 1;
            }
        }
        assert!(
            speech_open >= 10,
            "close-mic speech must still open cleanly after TV detection, got {speech_open}/35"
        );
    }

    #[test]
    fn dsp_rejects_mic_breathing_and_dog_barks_while_passing_speech() {
        let sr = 48_000.0f32;
        let mut cfg = VoiceSettings::default();
        cfg.noise_suppression = "enhanced".into();
        cfg.auto_sensitivity = false;
        cfg.threshold_db = -40.0;
        cfg.input_volume = 100.0;

        // Deterministic PRNG for turbulent breath/bark noise
        let mut seed: u32 = 0x1234_5678;
        let mut next_rand = || -> f32 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed >> 8) as f32 / 8_388_608.0) - 1.0
        };

        // 1. Close-mic low wind puff (-26 dB) -> 0 opens + Breath detected
        let mut dsp_puff = DspProcessor::new(sr);
        let mut lp = 0.0f32;
        let mut puff_open = 0usize;
        for _ in 0..45 {
            let mut blk = Vec::with_capacity(480);
            for _ in 0..480 {
                lp = lp * 0.96 + next_rand() * 0.04;
                blk.push(lp * 0.45);
            }
            let (st, _) = dsp_puff.process_block(&mut blk, &cfg);
            if st.open {
                puff_open += 1;
            }
        }
        assert_eq!(puff_open, 0, "close-mic wind puff must not open gate");

        // 2. Close-mic exhale air hiss (-28 dB) -> 0 opens + Breath detected
        let mut dsp_hiss = DspProcessor::new(sr);
        let mut prev_n = 0.0f32;
        let mut hiss_open = 0usize;
        for _ in 0..45 {
            let mut blk = Vec::with_capacity(480);
            for _ in 0..480 {
                let w = next_rand();
                let hp = w - 0.85 * prev_n;
                prev_n = w;
                blk.push(hp * 0.09);
            }
            let (st, _) = dsp_hiss.process_block(&mut blk, &cfg);
            if st.open {
                hiss_open += 1;
            }
        }
        assert_eq!(hiss_open, 0, "close-mic exhale air hiss must not open gate");
        assert_eq!(dsp_hiss.bg_kind, BackgroundNoiseKind::Breath);

        // 3. Small dog yap (650 Hz + 1300 Hz resonant bark burst, -20 dB) -> 0 opens + Bark detected
        let mut dsp_yap = DspProcessor::new(sr);
        let mut yap_open = 0usize;
        for fi in 0..25 {
            let mut blk: Vec<f32> = (0..480)
                .map(|i| {
                    let t = (fi * 480 + i) as f32 / sr;
                    (0.65 * (2.0 * std::f32::consts::PI * 650.0 * t).sin()
                        + 0.35 * (2.0 * std::f32::consts::PI * 1300.0 * t).sin()
                        + 0.15 * next_rand())
                        * 0.16
                })
                .collect();
            let (st, _) = dsp_yap.process_block(&mut blk, &cfg);
            if st.open {
                yap_open += 1;
            }
        }
        assert_eq!(yap_open, 0, "small dog yap must not open gate");
        assert_eq!(dsp_yap.bg_kind, BackgroundNoiseKind::Bark);

        // 4. Medium dog bark (480/960/1440 Hz + rough noise, -18 dB) -> 0 opens
        let mut dsp_bark = DspProcessor::new(sr);
        let mut bark_open = 0usize;
        for fi in 0..25 {
            let mut blk: Vec<f32> = (0..480)
                .map(|i| {
                    let t = (fi * 480 + i) as f32 / sr;
                    (0.55 * (2.0 * std::f32::consts::PI * 480.0 * t).sin()
                        + 0.40 * (2.0 * std::f32::consts::PI * 960.0 * t).sin()
                        + 0.20 * (2.0 * std::f32::consts::PI * 1440.0 * t).sin()
                        + 0.20 * next_rand())
                        * 0.18
                })
                .collect();
            let (st, _) = dsp_bark.process_block(&mut blk, &cfg);
            if st.open {
                bark_open += 1;
            }
        }
        assert_eq!(bark_open, 0, "medium dog bark must not open gate");

        // 5. Female human voice (/a/ at 220 Hz fundamental with F1/F2/F3 formants) -> opens cleanly!
        let mut dsp_fem = DspProcessor::new(sr);
        let mut fem_open = 0usize;
        let fem_formants = [(850.0f32, 80.0f32, 1.0f32), (1220.0, 100.0, 0.75), (2810.0, 140.0, 0.35)];
        for fi in 0..35 {
            let mut blk: Vec<f32> = (0..480)
                .map(|i| {
                    let t = (fi * 480 + i) as f32 / sr;
                    let f0 = 220.0 + 14.0 * (2.0 * std::f32::consts::PI * 2.5 * t).sin();
                    let mut acc = 0.0f32;
                    for h in 1..=22 {
                        let fh = f0 * h as f32;
                        if fh > 5500.0 {
                            break;
                        }
                        let g = 1.0 / (h as f32).powf(1.05);
                        let mut fg = 0.15f32;
                        for &(fc, bw, amp) in &fem_formants {
                            fg += amp / (1.0 + ((fh - fc) / bw).powi(2));
                        }
                        acc += g * fg * (2.0 * std::f32::consts::PI * fh * t + h as f32 * 0.6).sin();
                    }
                    acc * 0.09
                })
                .collect();
            let (st, _) = dsp_fem.process_block(&mut blk, &cfg);
            if st.open {
                fem_open += 1;
            }
        }
        assert!(
            fem_open >= 10,
            "female human speech must open gate cleanly, got only {fem_open}/35"
        );

        // 6. Closed-mouth human "hmm?" (nasal murmur with natural rising pitch glide) -> MUST pass!
        let mut dsp_hmm = DspProcessor::new(sr);
        let mut hmm_open = 0usize;
        let mut ph = 0.0f32;
        for fi in 0..30 {
            let mut blk = Vec::with_capacity(480);
            for i in 0..480 {
                let g_idx = (fi * 480 + i) as f32;
                let f0 = 122.0 + 36.0 * (g_idx / (30.0 * 480.0));
                ph += 2.0 * std::f32::consts::PI * f0 / sr;
                let mut acc = 0.0f32;
                for h in 1..=18 {
                    let fh = f0 * h as f32;
                    let g = 1.0 / (h as f32).powf(1.15);
                    let fg = 1.0 / (1.0 + ((fh - 260.0) / 90.0).powi(2))
                        + 0.28 / (1.0 + ((fh - 1250.0) / 140.0).powi(2));
                    acc += g * fg * (ph * h as f32).sin();
                }
                blk.push(acc * 0.095 + next_rand() * 0.002);
            }
            let (st, _) = dsp_hmm.process_block(&mut blk, &cfg);
            if st.open {
                hmm_open += 1;
            }
        }
        assert!(
            hmm_open >= 8,
            "human 'hmm?' nasal murmur must NOT be blocked as piano/breath, got only {hmm_open}/30"
        );

        // 7. Human "humph" (30ms /h/ breath onset + 70ms falling /ʌm/ nasal grunt + 30ms /f/ release) -> MUST pass!
        let mut dsp_humph = DspProcessor::new(sr);
        let mut humph_open = 0usize;
        let mut ph_h = 0.0f32;
        for fi in 0..16 {
            let mut blk = Vec::with_capacity(480);
            for i in 0..480 {
                let s = if fi < 3 {
                    // 30ms soft /h/ breath onset
                    next_rand() * 0.045
                } else if fi < 11 {
                    // 80ms falling voiced /ʌm/ nucleus
                    let frac = ((fi - 3) * 480 + i) as f32 / (8.0 * 480.0);
                    let f0 = 168.0 - 52.0 * frac;
                    ph_h += 2.0 * std::f32::consts::PI * f0 / sr;
                    let mut acc = 0.0f32;
                    for h in 1..=18 {
                        let fh = f0 * h as f32;
                        let g = 1.0 / (h as f32).powf(1.10);
                        let fg = 1.0 / (1.0 + ((fh - 520.0) / 120.0).powi(2))
                            + 0.45 / (1.0 + ((fh - 1150.0) / 140.0).powi(2));
                        acc += g * fg * (ph_h * h as f32).sin();
                    }
                    acc * 0.11 + next_rand() * 0.002
                } else {
                    // 50ms /f/ unvoiced release
                    next_rand() * 0.025
                };
                blk.push(s);
            }
            let (st, _) = dsp_humph.process_block(&mut blk, &cfg);
            if st.open {
                humph_open += 1;
            }
        }
        assert!(
            humph_open >= 5,
            "human 'humph' must NOT be blocked by breath/shock guard, got only {humph_open}/16"
        );
    }

    #[test]
    #[ignore = "uses real dpdfnet2_48khz_hr.onnx + /tmp/tawks_dpdf_test.wav to verify voice passes cleanly after silence"]
    fn dsp_dpdfnet_wakeup_from_silence_passes_real_speech() {
        let info = dpdfnet::model_info(dpdfnet::DEFAULT_DPDFNET_MODEL);
        let path = dpdfnet::model_path(info.id);
        assert!(path.exists(), "missing model at {:?}", path);
        let bytes = std::fs::read("/tmp/tawks_dpdf_test.wav").expect("read /tmp/tawks_dpdf_test.wav");
        let speech: Vec<f32> = bytes[44..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
            .collect();

        for (label, scale) in [("normal", 0.35f32), ("soft", 0.08f32)] {
            let mut dsp = DspProcessor::new(48_000.0);
            dsp.dpdfnet = Some(DpdfNetEngine::load(info.id, &path).expect("load dpdfnet"));
            dsp.dpdfnet_loaded_id = info.id.to_string();
            dsp.dpdfnet_last_gen = DPDFNET_MODEL_GEN.load(Ordering::Relaxed);

            let mut cfg = VoiceSettings::default();
            cfg.noise_suppression = "maximum".into();
            cfg.auto_sensitivity = false;
            cfg.threshold_db = -40.0;
            cfg.input_volume = 100.0;

            // 3.0s of quiet room floor so DPDFNet goes to sleep after its 2.5s hangover
            for _ in 0..300 {
                let mut blk = vec![0.0001f32; 480];
                let (st, _) = dsp.process_block(&mut blk, &cfg);
                assert!(!st.open, "silence must stay closed");
            }
            assert_eq!(dsp.dpdfnet_active_hold, 0, "DPDFNet should sleep during silence");

            // Now feed real spoken voice immediately after silence
            let n_frames = (speech.len() / 480).min(180);
            let mut open_frames = 0usize;
            let mut first_open: Option<usize> = None;
            let mut max_out_rms = 0.0f32;
            for fi in 0..n_frames {
                let mut blk: Vec<f32> = speech[fi * 480..(fi + 1) * 480]
                    .iter()
                    .map(|&s| s * scale)
                    .collect();
                let (st, rms) = dsp.process_block(&mut blk, &cfg);
                if st.open {
                    open_frames += 1;
                    if first_open.is_none() {
                        first_open = Some(fi);
                    }
                }
                max_out_rms = max_out_rms.max(rms);
            }
            eprintln!(
                "[dsp dpdfnet wakeup] {label} (scale={scale}): open={open_frames}/{n_frames}, first_open={first_open:?}, max_out_rms={max_out_rms:.4}"
            );
            assert!(
                open_frames >= 60,
                "{label} speech after silence was blocked: open={open_frames}/{n_frames}, first_open={first_open:?}"
            );
            assert!(
                max_out_rms > 0.02,
                "{label} speech output RMS too low: {max_out_rms:.5}"
            );
        }
    }
}
