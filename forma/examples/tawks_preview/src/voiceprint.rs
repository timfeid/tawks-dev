//! On-device Speaker Voiceprint Verification (`WeSpeaker CAM++ LM` via `tract-onnx`).
//!
//! Computes 80-bin Kaldi log-mel filterbanks (16 kHz, 25 ms window, 10 ms hop, global-mean CMN)
//! over 1.0-second windows (`[1, 100, 80]`) and extracts L2-normalized 512-dim speaker embeddings.
//! Runs on a dedicated background worker thread only when speech is active so the real-time mic
//! DSP thread never blocks and idle CPU stays at 0%.

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Fixed inference window length in 10 ms frames (`100` frames = `1.015 s` @ 16 kHz).
/// Using a static `[1, 100, 80]` shape lets `tract-onnx` fuse and reuse a single `SimpleState`.
pub const VOICEPRINT_FRAMES: usize = 100;
pub const VOICEPRINT_MELS: usize = 80;
pub const VOICEPRINT_SR: usize = 16_000;
pub const VOICEPRINT_WIN_SAMPLES: usize = 400; // 25 ms @ 16 kHz
pub const VOICEPRINT_HOP_SAMPLES: usize = 160; // 10 ms @ 16 kHz
pub const VOICEPRINT_WINDOW_SAMPLES_16K: usize =
    (VOICEPRINT_FRAMES - 1) * VOICEPRINT_HOP_SAMPLES + VOICEPRINT_WIN_SAMPLES; // 16,240 samples (~1.015s)
pub const VOICEPRINT_EMBEDDING_DIM: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceprintModelInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub subtitle: &'static str,
    pub filename: &'static str,
    pub url: &'static str,
    pub size_bytes: u64,
    pub sha256: &'static str,
}

pub const VOICEPRINT_MODEL: VoiceprintModelInfo = VoiceprintModelInfo {
    id: "wespeaker_campplus_lm",
    label: "WeSpeaker CAM++ · Voiceprint",
    subtitle: "On-device speaker ID · English VoxCeleb · 27.9 MB",
    filename: "wespeaker_en_voxceleb_CAM++_LM.onnx",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/wespeaker_en_voxceleb_CAM%2B%2B_LM.onnx",
    size_bytes: 29_281_678,
    sha256: "0be5daa2973ccf935ff75016ac908e78a2b8bba6b0d92a4d51474a6f4e767704",
};

#[derive(Clone, Debug, PartialEq)]
pub enum VoiceprintDownloadState {
    NotDownloaded,
    Downloading { downloaded: u64, total: u64 },
    Ready,
    Error(String),
}

static DOWNLOAD_STATE: OnceLock<Mutex<VoiceprintDownloadState>> = OnceLock::new();
static CATALOG_GEN: AtomicU64 = AtomicU64::new(1);

fn download_state_cell() -> &'static Mutex<VoiceprintDownloadState> {
    DOWNLOAD_STATE.get_or_init(|| Mutex::new(VoiceprintDownloadState::NotDownloaded))
}

pub fn model_path() -> PathBuf {
    crate::dpdfnet::models_dir().join(VOICEPRINT_MODEL.filename)
}

pub fn is_model_downloaded() -> bool {
    let path = model_path();
    std::fs::metadata(&path)
        .map(|m| m.is_file() && m.len() == VOICEPRINT_MODEL.size_bytes)
        .unwrap_or(false)
}

#[allow(dead_code)]
pub fn model_catalog_gen() -> u64 {
    CATALOG_GEN.load(Ordering::Relaxed)
}

fn bump_catalog_gen() {
    CATALOG_GEN.fetch_add(1, Ordering::SeqCst);
}

pub fn model_download_state() -> VoiceprintDownloadState {
    if let Ok(g) = download_state_cell().lock() {
        if matches!(
            *g,
            VoiceprintDownloadState::Downloading { .. } | VoiceprintDownloadState::Error(_)
        ) {
            return g.clone();
        }
    }
    if is_model_downloaded() {
        VoiceprintDownloadState::Ready
    } else {
        VoiceprintDownloadState::NotDownloaded
    }
}

fn set_download_state(st: VoiceprintDownloadState) {
    if let Ok(mut g) = download_state_cell().lock() {
        *g = st;
    }
    bump_catalog_gen();
}

pub fn start_model_download(on_change: Option<Arc<dyn Fn() + Send + Sync + 'static>>) {
    if is_model_downloaded() {
        set_download_state(VoiceprintDownloadState::Ready);
        if let Some(cb) = on_change {
            cb();
        }
        return;
    }
    if matches!(
        model_download_state(),
        VoiceprintDownloadState::Downloading { .. }
    ) {
        return;
    }
    set_download_state(VoiceprintDownloadState::Downloading {
        downloaded: 0,
        total: VOICEPRINT_MODEL.size_bytes,
    });
    if let Some(ref cb) = on_change {
        cb();
    }
    std::thread::Builder::new()
        .name("voiceprint-dl".into())
        .spawn(move || {
            let res = download_model_blocking(|downloaded, total| {
                set_download_state(VoiceprintDownloadState::Downloading { downloaded, total });
                if let Some(ref cb) = on_change {
                    cb();
                }
            });
            match res {
                Ok(_) => {
                    set_download_state(VoiceprintDownloadState::Ready);
                    crate::voice::notify_voiceprint_changed();
                }
                Err(err) => {
                    eprintln!("[voiceprint] download failed: {err}");
                    set_download_state(VoiceprintDownloadState::Error(err));
                }
            }
            if let Some(ref cb) = on_change {
                cb();
            }
        })
        .ok();
}

fn download_model_blocking(mut on_progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let dir = crate::dpdfnet::models_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("create models dir failed: {e}"))?;
    let final_path = dir.join(VOICEPRINT_MODEL.filename);
    let part_path = dir.join(format!("{}.part", VOICEPRINT_MODEL.filename));

    let url = std::env::var("VOICEPRINT_MODEL_URL")
        .unwrap_or_else(|_| VOICEPRINT_MODEL.url.to_string());
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(90))
        .build();
    let resp = agent
        .get(&url)
        .set("User-Agent", crate::stack::USER_AGENT)
        .call()
        .map_err(|e| format!("HTTP download failed: {e}"))?;

    let total = resp
        .header("content-length")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(VOICEPRINT_MODEL.size_bytes);

    let mut reader = resp.into_reader();
    let mut file =
        std::fs::File::create(&part_path).map_err(|e| format!("create temp file failed: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_notify = Instant::now();

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("read stream failed: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("write file failed: {e}"))?;
        hasher.update(&buf[..n]);
        downloaded += n as u64;
        if last_notify.elapsed() >= Duration::from_millis(120) {
            on_progress(downloaded, total.max(downloaded));
            last_notify = Instant::now();
        }
    }
    file.flush().map_err(|e| format!("flush failed: {e}"))?;
    drop(file);

    let actual_hash = format!("{:x}", hasher.finalize());
    if !VOICEPRINT_MODEL.sha256.is_empty() && actual_hash != VOICEPRINT_MODEL.sha256 {
        let _ = std::fs::remove_file(&part_path);
        return Err(format!(
            "SHA-256 mismatch (expected {}..., got {}...)",
            &VOICEPRINT_MODEL.sha256[..12],
            &actual_hash[..12.min(actual_hash.len())]
        ));
    }

    std::fs::rename(&part_path, &final_path)
        .map_err(|e| format!("finalize model file failed: {e}"))?;
    on_progress(downloaded, downloaded);
    Ok(final_path)
}

#[allow(dead_code)]
pub fn delete_model() -> Result<(), String> {
    let path = model_path();
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    let part = crate::dpdfnet::models_dir().join(format!("{}.part", VOICEPRINT_MODEL.filename));
    let _ = std::fs::remove_file(part);
    set_download_state(VoiceprintDownloadState::NotDownloaded);
    crate::voice::notify_voiceprint_changed();
    Ok(())
}

/// Low-pass anti-aliasing 3:1 decimator (`48 kHz -> 16 kHz`) with zero heap allocation.
/// Uses a symmetric 9-tap Blackman-windowed sinc kernel (~7.0 kHz cutoff) for clean downsampling.
pub fn decimate_48k_to_16k(in_48k: &[f32], out_16k: &mut Vec<f32>) {
    const TAPS: [f32; 9] = [
        -0.0124, 0.0117, 0.1149, 0.2512, 0.2692, 0.2512, 0.1149, 0.0117, -0.0124,
    ];
    let n = in_48k.len();
    out_16k.clear();
    out_16k.reserve(n / 3);
    let mut i = 0usize;
    while i + 2 < n {
        let center = i as isize + 1;
        let mut acc = 0.0f32;
        for (k, &w) in TAPS.iter().enumerate() {
            let idx = (center + k as isize - 4).clamp(0, (n - 1) as isize) as usize;
            acc += in_48k[idx] * w;
        }
        out_16k.push(acc);
        i += 3;
    }
}

/// Kaldi-compatible 80-bin log-mel filterbank extractor (`16 kHz`, 25ms Hamming window, 10ms hop,
/// `preemph = 0.97`, `20 Hz .. 8000 Hz`, per-bin global-mean CMN).
pub struct KaldiFbank80 {
    fft: Arc<dyn RealToComplex<f32>>,
    window: [f32; VOICEPRINT_WIN_SAMPLES],
    mel_bins: Vec<(usize, Vec<(usize, f32)>)>, // (mel_idx, [(fft_bin, weight)])
    fft_in: Vec<f32>,
    fft_out: Vec<Complex<f32>>,
    fft_scratch: Vec<Complex<f32>>,
}

impl KaldiFbank80 {
    pub fn new() -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(512);
        let fft_scratch = fft.make_scratch_vec();

        // Kaldi Povey window: `(0.5 - 0.5 * cos(2*pi*i/(N-1)))^0.85` (standard in sherpa-onnx / kaldi-native-fbank)
        let mut window = [0.0f32; VOICEPRINT_WIN_SAMPLES];
        let denom = (VOICEPRINT_WIN_SAMPLES - 1) as f64;
        for (i, w) in window.iter_mut().enumerate() {
            let hann = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / denom).cos();
            *w = hann.max(0.0).powf(0.85) as f32;
        }

        // Build 80 triangular mel filterbanks on 257 FFT bins (0 .. 8000 Hz, low_freq = 20 Hz)
        let hz_to_mel = |hz: f64| 1127.0 * (1.0 + hz / 700.0).ln();
        let mel_low = hz_to_mel(20.0);
        let mel_high = hz_to_mel(8000.0);
        let mel_delta = (mel_high - mel_low) / (VOICEPRINT_MELS + 1) as f64;
        let fft_bin_width = VOICEPRINT_SR as f64 / 512.0;

        let mut mel_bins = Vec::with_capacity(VOICEPRINT_MELS);
        for m in 0..VOICEPRINT_MELS {
            let left_mel = mel_low + (m as f64) * mel_delta;
            let center_mel = mel_low + ((m + 1) as f64) * mel_delta;
            let right_mel = mel_low + ((m + 2) as f64) * mel_delta;
            let mut weights = Vec::new();
            for bin in 0..257usize {
                let freq = bin as f64 * fft_bin_width;
                let mel = hz_to_mel(freq);
                let up = (mel - left_mel) / (center_mel - left_mel);
                let down = (right_mel - mel) / (right_mel - center_mel);
                let w = up.min(down);
                if w > 0.0 {
                    weights.push((bin, w as f32));
                }
            }
            mel_bins.push((m, weights));
        }

        Self {
            fft,
            window,
            mel_bins,
            fft_in: vec![0.0; 512],
            fft_out: vec![Complex::new(0.0, 0.0); 257],
            fft_scratch,
        }
    }

    /// Extract `[VOICEPRINT_FRAMES, VOICEPRINT_MELS]` flattened row-major features with global-mean CMN.
    /// `pcm_16k` must contain at least `VOICEPRINT_WINDOW_SAMPLES_16K` samples (normalized `[-1, 1]`).
    pub fn extract_window(&mut self, pcm_16k: &[f32], out_feats: &mut [f32]) {
        debug_assert_eq!(out_feats.len(), VOICEPRINT_FRAMES * VOICEPRINT_MELS);
        let mut bin_sums = [0.0f64; VOICEPRINT_MELS];

        for t in 0..VOICEPRINT_FRAMES {
            let start = t * VOICEPRINT_HOP_SAMPLES;
            let frame = &pcm_16k[start..start + VOICEPRINT_WIN_SAMPLES];

            // Scale to int16 range (matches Kaldi/WeSpeaker floor behavior) + subtract DC mean
            let mut mean = 0.0f32;
            for &s in frame {
                mean += s * 32768.0;
            }
            mean /= VOICEPRINT_WIN_SAMPLES as f32;

            // Pre-emphasis (0.97) + Povey window into zero-padded 512-point FFT buffer
            let mut prev = frame[0] * 32768.0 - mean;
            self.fft_in[0] = (prev * 0.03) * self.window[0];
            for i in 1..VOICEPRINT_WIN_SAMPLES {
                let cur = frame[i] * 32768.0 - mean;
                let pe = cur - 0.97 * prev;
                prev = cur;
                self.fft_in[i] = pe * self.window[i];
            }
            for x in &mut self.fft_in[VOICEPRINT_WIN_SAMPLES..] {
                *x = 0.0;
            }

            let _ = self.fft.process_with_scratch(
                &mut self.fft_in,
                &mut self.fft_out,
                &mut self.fft_scratch,
            );

            let row = &mut out_feats[t * VOICEPRINT_MELS..(t + 1) * VOICEPRINT_MELS];
            for &(m, ref weights) in &self.mel_bins {
                let mut e = 0.0f32;
                for &(bin, w) in weights {
                    let c = self.fft_out[bin];
                    e += (c.re * c.re + c.im * c.im) * w;
                }
                let log_e = e.max(1e-10).ln();
                row[m] = log_e;
                bin_sums[m] += log_e as f64;
            }
        }

        // Per-bin global-mean CMN (required by WeSpeaker ONNX models)
        let inv_t = 1.0 / VOICEPRINT_FRAMES as f64;
        for m in 0..VOICEPRINT_MELS {
            let mean = (bin_sums[m] * inv_t) as f32;
            for t in 0..VOICEPRINT_FRAMES {
                out_feats[t * VOICEPRINT_MELS + m] -= mean;
            }
        }
    }
}

pub fn l2_normalize(v: &mut [f32]) {
    let norm = v.iter().map(|&x| x * x).sum::<f32>().sqrt();
    if norm > 1e-8 {
        let inv = 1.0 / norm;
        for x in v.iter_mut() {
            *x *= inv;
        }
    }
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut na = 0.0f32;
    let mut nb = 0.0f32;
    for (&x, &y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = (na * nb).sqrt();
    if denom > 1e-8 {
        (dot / denom).clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

pub fn average_l2_embeddings(embs: &[Vec<f32>]) -> Option<Vec<f32>> {
    let first = embs.first()?;
    if first.is_empty() {
        return None;
    }
    let mut acc = vec![0.0f32; first.len()];
    let mut count = 0usize;
    for e in embs {
        if e.len() != acc.len() {
            continue;
        }
        let mut norm_e = e.clone();
        l2_normalize(&mut norm_e);
        for (dst, &src) in acc.iter_mut().zip(norm_e.iter()) {
            *dst += src;
        }
        count += 1;
    }
    if count == 0 {
        return None;
    }
    l2_normalize(&mut acc);
    Some(acc)
}

#[cfg(feature = "dpdfnet")]
mod runtime {
    use super::*;
    use tract_onnx::prelude::*;

    type VpPlan = Arc<tract_onnx::prelude::RunnableModel<TypedFact, Box<dyn TypedOp>>>;
    type VpState = tract_onnx::tract_core::plan::SimpleState<TypedFact, Box<dyn TypedOp>>;

    pub struct VoiceprintEngine {
        exec_state: VpState,
        fbank: KaldiFbank80,
        feats_buf: Vec<f32>,
    }

    impl VoiceprintEngine {
        pub fn load(onnx_path: &Path) -> Result<Self, String> {
            let onnx = tract_onnx::onnx();
            let plan: VpPlan = onnx
                .model_for_path(onnx_path)
                .map_err(|e| format!("parse voiceprint ONNX failed: {e}"))?
                .with_input_fact(
                    0,
                    f32::fact([1usize, VOICEPRINT_FRAMES, VOICEPRINT_MELS]).into(),
                )
                .map_err(|e| format!("set voiceprint input fact failed: {e}"))?
                .into_optimized()
                .map_err(|e| format!("optimize voiceprint graph failed: {e}"))?
                .into_runnable()
                .map_err(|e| format!("build voiceprint runnable failed: {e}"))?;
            let exec_state = tract_onnx::tract_core::plan::SimpleState::new(&plan)
                .map_err(|e| format!("spawn voiceprint state failed: {e}"))?;
            Ok(Self {
                exec_state,
                fbank: KaldiFbank80::new(),
                feats_buf: vec![0.0; VOICEPRINT_FRAMES * VOICEPRINT_MELS],
            })
        }

        /// Compute an L2-normalized 512-dim speaker embedding for a 1.015s (`16,240`-sample) 16 kHz slice.
        pub fn embed_window_16k(&mut self, pcm_16k: &[f32]) -> Result<(Vec<f32>, Duration), String> {
            if pcm_16k.len() < VOICEPRINT_WINDOW_SAMPLES_16K {
                return Err(format!(
                    "expected at least {} samples @ 16kHz, got {}",
                    VOICEPRINT_WINDOW_SAMPLES_16K,
                    pcm_16k.len()
                ));
            }
            let t0 = Instant::now();
            self.fbank.extract_window(pcm_16k, &mut self.feats_buf);
            let input = Tensor::from_shape(
                &[1, VOICEPRINT_FRAMES, VOICEPRINT_MELS],
                &self.feats_buf,
            )
            .map_err(|e| format!("feats tensor failed: {e}"))?;
            let outputs = self
                .exec_state
                .run(tvec!(input.into()))
                .map_err(|e| format!("voiceprint inference failed: {e}"))?;
            let first = outputs
                .first()
                .ok_or("voiceprint model produced no outputs")?;
            let view = first
                .to_plain_array_view::<f32>()
                .map_err(|e| format!("extract embedding view failed: {e}"))?;
            let mut emb: Vec<f32> = view.iter().copied().collect();
            if emb.is_empty() || !emb.iter().all(|v| v.is_finite()) {
                return Err("voiceprint produced non-finite or empty embedding".into());
            }
            l2_normalize(&mut emb);
            Ok((emb, t0.elapsed()))
        }

        /// Compute a robust enrolled voiceprint centroid across overlapping 1.0s windows of `pcm_16k`.
        pub fn enroll_from_pcm_16k(&mut self, pcm_16k: &[f32]) -> Result<(Vec<f32>, usize), String> {
            if pcm_16k.len() < VOICEPRINT_WINDOW_SAMPLES_16K {
                return Err("Need at least 1.1 seconds of speech to build a voiceprint".into());
            }
            let stride = VOICEPRINT_SR / 2; // 0.5s hop across enrollment speech
            let mut embs = Vec::new();
            let mut pos = 0usize;
            while pos + VOICEPRINT_WINDOW_SAMPLES_16K <= pcm_16k.len() {
                let win = &pcm_16k[pos..pos + VOICEPRINT_WINDOW_SAMPLES_16K];
                let rms = (win.iter().map(|&s| s * s).sum::<f32>() / win.len() as f32).sqrt();
                if rms >= 0.005 {
                    let (emb, _) = self.embed_window_16k(win)?;
                    embs.push(emb);
                }
                pos += stride;
            }
            if embs.is_empty() {
                // Fallback to the full tail if the user spoke very softly
                let tail = &pcm_16k[pcm_16k.len() - VOICEPRINT_WINDOW_SAMPLES_16K..];
                let (emb, _) = self.embed_window_16k(tail)?;
                embs.push(emb);
            }
            let count = embs.len();
            let centroid =
                average_l2_embeddings(&embs).ok_or("Could not average speaker embeddings")?;
            Ok((centroid, count))
        }
    }
}

#[cfg(feature = "dpdfnet")]
pub use runtime::VoiceprintEngine;

#[cfg(not(feature = "dpdfnet"))]
pub struct VoiceprintEngine;

#[cfg(not(feature = "dpdfnet"))]
impl VoiceprintEngine {
    pub fn load(_onnx_path: &Path) -> Result<Self, String> {
        Err("Built without `dpdfnet` Cargo feature".into())
    }
    pub fn embed_window_16k(&mut self, _pcm_16k: &[f32]) -> Result<(Vec<f32>, Duration), String> {
        Err("Built without `dpdfnet` Cargo feature".into())
    }
    pub fn enroll_from_pcm_16k(&mut self, _pcm_16k: &[f32]) -> Result<(Vec<f32>, usize), String> {
        Err("Built without `dpdfnet` Cargo feature".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kaldi_fbank_produces_zero_mean_finite_features() {
        let mut fbank = KaldiFbank80::new();
        let pcm: Vec<f32> = (0..VOICEPRINT_WINDOW_SAMPLES_16K)
            .map(|i| {
                let t = i as f32 / VOICEPRINT_SR as f32;
                0.2 * (2.0 * std::f32::consts::PI * 220.0 * t).sin()
                    + 0.1 * (2.0 * std::f32::consts::PI * 880.0 * t).sin()
            })
            .collect();
        let mut feats = vec![0.0f32; VOICEPRINT_FRAMES * VOICEPRINT_MELS];
        fbank.extract_window(&pcm, &mut feats);
        assert!(feats.iter().all(|v| v.is_finite()));
        for m in 0..VOICEPRINT_MELS {
            let mean: f32 = (0..VOICEPRINT_FRAMES)
                .map(|t| feats[t * VOICEPRINT_MELS + m])
                .sum::<f32>()
                / VOICEPRINT_FRAMES as f32;
            assert!(mean.abs() < 1e-4, "CMN bin {m} mean not zero: {mean}");
        }
    }

    #[test]
    fn cosine_and_centroid_math() {
        let a = vec![1.0, 0.0, 0.0];
        let b = vec![0.0, 1.0, 0.0];
        let c = vec![0.8, 0.6, 0.0];
        assert!((cosine_similarity(&a, &a) - 1.0).abs() < 1e-6);
        assert!(cosine_similarity(&a, &b).abs() < 1e-6);
        assert!((cosine_similarity(&a, &c) - 0.8).abs() < 1e-6);
        let avg = average_l2_embeddings(&[a, c]).unwrap();
        let norm = avg.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-5);
    }

    #[test]
    #[ignore = "loads downloaded wespeaker_en_voxceleb_CAM++_LM.onnx and verifies same-vs-different speaker cosine separation"]
    fn voiceprint_live_onnx_speaker_discrimination_test() {
        let path = model_path();
        assert!(path.exists(), "missing voiceprint model at {:?}", path);
        let mut engine = VoiceprintEngine::load(&path).expect("load VoiceprintEngine");

        let read_wav_16k = |p: &str| -> Vec<f32> {
            let bytes = std::fs::read(p).expect(p);
            // Find "data" chunk cleanly (macOS `say` adds a FLLR chunk before data)
            let mut off = 12usize;
            while off + 8 <= bytes.len() {
                let tag = &bytes[off..off + 4];
                let sz = u32::from_le_bytes([
                    bytes[off + 4],
                    bytes[off + 5],
                    bytes[off + 6],
                    bytes[off + 7],
                ]) as usize;
                off += 8;
                if tag == b"data" {
                    let end = (off + sz).min(bytes.len());
                    return bytes[off..end]
                        .chunks_exact(2)
                        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                        .collect();
                }
                off = off.saturating_add(sz + (sz % 2));
            }
            panic!("no data chunk in {p}");
        };

        let enroll_a = read_wav_16k("/tmp/vp_enroll_a.wav");
        let test_a = read_wav_16k("/tmp/vp_test_a.wav");
        let test_b = read_wav_16k("/tmp/vp_test_b.wav");

        let (centroid_a, n_wins) = engine.enroll_from_pcm_16k(&enroll_a).expect("enroll A");
        let (emb_a, dur_a) = engine
            .embed_window_16k(&test_a[..VOICEPRINT_WINDOW_SAMPLES_16K])
            .expect("embed test A");
        let (emb_b, dur_b) = engine
            .embed_window_16k(&test_b[..VOICEPRINT_WINDOW_SAMPLES_16K])
            .expect("embed test B");

        let sim_same = cosine_similarity(&centroid_a, &emb_a);
        let sim_diff = cosine_similarity(&centroid_a, &emb_b);
        eprintln!(
            "[voiceprint live] enroll_wins={n_wins}, dim={}, infer_ms={:.1}/{:.1}, same={sim_same:.3}, diff={sim_diff:.3}, margin={:.3}",
            centroid_a.len(),
            dur_a.as_secs_f64() * 1000.0,
            dur_b.as_secs_f64() * 1000.0,
            sim_same - sim_diff
        );
        assert_eq!(centroid_a.len(), VOICEPRINT_EMBEDDING_DIM);
        assert!(
            sim_same > 0.50 && sim_same - sim_diff > 0.25,
            "Expected clear speaker separation (same={sim_same:.3}, diff={sim_diff:.3})"
        );
    }
}
