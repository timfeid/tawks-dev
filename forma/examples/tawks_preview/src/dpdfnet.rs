//! DPDFNet (Apache-2.0, `ceva-ip/DPDFNet`) streaming causal speech enhancement engine,
//! causal Vorbis-window STFT/ISTFT (`realfft`), and on-demand verified ONNX model manager.
//!
//! Supports selectable 48 kHz High-Resolution (`dpdfnet2_48khz_hr`, `dpdfnet8_48khz_hr`)
//! and lighter 16 kHz (`dpdfnet2`, `baseline`) models downloaded on demand into
//! `FORMA_DATA_DIR/models/` with SHA-256 verification.

use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};
use realfft::num_complex::Complex;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DpdfModelInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub subtitle: &'static str,
    pub filename: &'static str,
    pub sample_rate: u32,
    pub size_bytes: u64,
    pub sha256: &'static str,
    pub recommended: bool,
}

pub const DEFAULT_DPDFNET_MODEL: &str = "dpdfnet2_48khz_hr";

/// Official pre-exported ONNX models from `https://huggingface.co/Ceva-IP/DPDFNet` (Apache-2.0).
pub const DPDFNET_MODELS: &[DpdfModelInfo] = &[
    DpdfModelInfo {
        id: "dpdfnet2_48khz_hr",
        label: "DPDFNet 2 · 48 kHz HD",
        subtitle: "Recommended · full-band 48 kHz voice · 10.0 MB",
        filename: "dpdfnet2_48khz_hr.onnx",
        sample_rate: 48_000,
        size_bytes: 10_493_337,
        sha256: "7f0575a5cec0ba4ffd8f8bd657e06d007e4ccdd955d76faab922b9d3291dc14b",
        recommended: true,
    },
    DpdfModelInfo {
        id: "dpdfnet8_48khz_hr",
        label: "DPDFNet 8 · 48 kHz Studio",
        subtitle: "Heaviest noise rejection · desktop CPUs · 14.2 MB",
        filename: "dpdfnet8_48khz_hr.onnx",
        sample_rate: 48_000,
        size_bytes: 14_857_107,
        sha256: "7b3afbb260a08fe9af3d16e3bda992971be1e7e951d1dee7c2d235f5c43f5631",
        recommended: false,
    },
    DpdfModelInfo {
        id: "dpdfnet2",
        label: "DPDFNet 2 · 16 kHz Light",
        subtitle: "Lower CPU / battery usage · 9.7 MB",
        filename: "dpdfnet2.onnx",
        sample_rate: 16_000,
        size_bytes: 10_178_747,
        sha256: "4f0ee28935b4a32abecc717d745416976565834d839601acf43031094b4dc94c",
        recommended: false,
    },
    DpdfModelInfo {
        id: "baseline",
        label: "DPDFNet Baseline · 16 kHz",
        subtitle: "Ultra-light neural suppressor · 8.3 MB",
        filename: "baseline.onnx",
        sample_rate: 16_000,
        size_bytes: 8_722_707,
        sha256: "371d26182aff0e1e0d31354e24c81f79cd57458f5a7dd003fc10a7ebf64255e0",
        recommended: false,
    },
];

pub fn model_info(id: &str) -> &'static DpdfModelInfo {
    DPDFNET_MODELS
        .iter()
        .find(|m| m.id == id)
        .unwrap_or(&DPDFNET_MODELS[0])
}

pub fn model_download_url(info: &DpdfModelInfo) -> String {
    let base = std::env::var("DPDFNET_HF_BASE_URL")
        .unwrap_or_else(|_| "https://huggingface.co".to_string());
    let repo = std::env::var("DPDFNET_HF_REPO")
        .unwrap_or_else(|_| "Ceva-IP/DPDFNet".to_string());
    format!(
        "{}/{}/resolve/main/onnx/{}",
        base.trim_end_matches('/'),
        repo.trim_matches('/'),
        info.filename
    )
}

pub fn models_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("DPDFNET_MODEL_DIR") {
        if !override_dir.trim().is_empty() {
            return PathBuf::from(override_dir);
        }
    }
    crate::stack::data_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("forma-tawks"))
        .join("models")
}

pub fn model_path(id: &str) -> PathBuf {
    models_dir().join(model_info(id).filename)
}

pub fn is_model_downloaded(id: &str) -> bool {
    let info = model_info(id);
    let path = model_path(info.id);
    std::fs::metadata(&path)
        .map(|m| m.is_file() && m.len() == info.size_bytes)
        .unwrap_or(false)
}

#[allow(dead_code)]
pub fn downloaded_model_count() -> usize {
    DPDFNET_MODELS
        .iter()
        .filter(|m| is_model_downloaded(m.id))
        .count()
}

#[derive(Clone, Debug, PartialEq)]
pub enum ModelDownloadState {
    NotDownloaded,
    Downloading { downloaded: u64, total: u64 },
    Ready,
    Error(String),
}

static DOWNLOAD_STATES: OnceLock<Mutex<HashMap<String, ModelDownloadState>>> = OnceLock::new();
static MODEL_CATALOG_GEN: AtomicU64 = AtomicU64::new(1);

fn download_states() -> &'static Mutex<HashMap<String, ModelDownloadState>> {
    DOWNLOAD_STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

#[allow(dead_code)]
pub fn model_catalog_gen() -> u64 {
    MODEL_CATALOG_GEN.load(Ordering::Relaxed)
}

pub fn bump_model_catalog_gen() {
    MODEL_CATALOG_GEN.fetch_add(1, Ordering::SeqCst);
}

pub fn model_download_state(id: &str) -> ModelDownloadState {
    let info = model_info(id);
    if let Ok(g) = download_states().lock() {
        if let Some(st) = g.get(info.id) {
            if matches!(st, ModelDownloadState::Downloading { .. } | ModelDownloadState::Error(_)) {
                return st.clone();
            }
        }
    }
    if is_model_downloaded(info.id) {
        ModelDownloadState::Ready
    } else {
        ModelDownloadState::NotDownloaded
    }
}

fn set_download_state(id: &str, state: ModelDownloadState) {
    if let Ok(mut g) = download_states().lock() {
        g.insert(id.to_string(), state);
    }
    bump_model_catalog_gen();
}

/// Download a DPDFNet ONNX model in the background with live progress & SHA-256 verification.
pub fn start_model_download(id: &str, on_change: Option<Arc<dyn Fn() + Send + Sync + 'static>>) {
    let info = model_info(id);
    if is_model_downloaded(info.id) {
        set_download_state(info.id, ModelDownloadState::Ready);
        if let Some(cb) = on_change {
            cb();
        }
        return;
    }
    if matches!(
        model_download_state(info.id),
        ModelDownloadState::Downloading { .. }
    ) {
        return;
    }

    set_download_state(
        info.id,
        ModelDownloadState::Downloading {
            downloaded: 0,
            total: info.size_bytes,
        },
    );
    if let Some(ref cb) = on_change {
        cb();
    }

    std::thread::Builder::new()
        .name(format!("dpdfnet-dl-{}", info.id))
        .spawn(move || {
            let res = download_model_blocking(info, |downloaded, total| {
                set_download_state(
                    info.id,
                    ModelDownloadState::Downloading { downloaded, total },
                );
                if let Some(ref cb) = on_change {
                    cb();
                }
            });
            match res {
                Ok(_path) => {
                    set_download_state(info.id, ModelDownloadState::Ready);
                    crate::voice::notify_dpdfnet_model_changed();
                }
                Err(err) => {
                    eprintln!("[dpdfnet] download failed for {}: {err}", info.id);
                    set_download_state(info.id, ModelDownloadState::Error(err));
                }
            }
            if let Some(ref cb) = on_change {
                cb();
            }
        })
        .ok();
}

fn download_model_blocking(
    info: &DpdfModelInfo,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    let dir = models_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("create models dir failed: {e}"))?;
    let final_path = dir.join(info.filename);
    let part_path = dir.join(format!("{}.part", info.filename));

    let url = model_download_url(info);
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .build();
    let resp = agent
        .get(&url)
        .set("User-Agent", crate::stack::USER_AGENT)
        .call()
        .map_err(|e| format!("HTTP download failed: {e}"))?;

    let total = resp
        .header("content-length")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(info.size_bytes);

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
    if !info.sha256.is_empty() && actual_hash != info.sha256 {
        let _ = std::fs::remove_file(&part_path);
        return Err(format!(
            "SHA-256 mismatch (expected {}..., got {}...)",
            &info.sha256[..12.min(info.sha256.len())],
            &actual_hash[..12.min(actual_hash.len())]
        ));
    }

    std::fs::rename(&part_path, &final_path)
        .map_err(|e| format!("finalize model file failed: {e}"))?;
    on_progress(downloaded, downloaded);
    Ok(final_path)
}

pub fn delete_model(id: &str) -> Result<(), String> {
    let info = model_info(id);
    let path = model_path(info.id);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    let part = models_dir().join(format!("{}.part", info.filename));
    let _ = std::fs::remove_file(part);
    set_download_state(info.id, ModelDownloadState::NotDownloaded);
    crate::voice::notify_dpdfnet_model_changed();
    Ok(())
}

/// Princen-Bradley Vorbis window satisfying `w[n]^2 + w[n + N/2]^2 == 1.0` at 50% overlap.
pub fn vorbis_window(n: usize) -> Vec<f32> {
    let half = (n as f64) * 0.5;
    (0..n)
        .map(|i| {
            let s = (0.5 * std::f64::consts::PI * (i as f64 + 0.5) / half).sin();
            (0.5 * std::f64::consts::PI * s * s).sin() as f32
        })
        .collect()
}

/// Causal 50%-overlap STFT/ISTFT engine matching `ceva-ip/DPDFNet`'s `StreamEnhancer`.
/// Uses `realfft` so non-power-of-two window sizes (`960` @ 48 kHz, `320` @ 16 kHz) run natively.
pub struct CausalStft {
    win_len: usize,
    hop_size: usize,
    freq_bins: usize,
    window: Vec<f32>,
    r2c: Arc<dyn RealToComplex<f32>>,
    c2r: Arc<dyn ComplexToReal<f32>>,
    in_window: Vec<f32>,
    fft_in: Vec<f32>,
    fft_spec: Vec<Complex<f32>>,
    ifft_out: Vec<f32>,
    ola_buf: Vec<f32>,
    r2c_scratch: Vec<Complex<f32>>,
    c2r_scratch: Vec<Complex<f32>>,
}

impl CausalStft {
    pub fn new(win_len: usize) -> Self {
        assert!(win_len >= 4 && win_len % 2 == 0, "win_len must be even");
        let hop_size = win_len / 2;
        let freq_bins = win_len / 2 + 1;
        let mut planner = RealFftPlanner::<f32>::new();
        let r2c = planner.plan_fft_forward(win_len);
        let c2r = planner.plan_fft_inverse(win_len);
        let r2c_scratch = r2c.make_scratch_vec();
        let c2r_scratch = c2r.make_scratch_vec();
        Self {
            win_len,
            hop_size,
            freq_bins,
            window: vorbis_window(win_len),
            r2c,
            c2r,
            in_window: vec![0.0; win_len],
            fft_in: vec![0.0; win_len],
            fft_spec: vec![Complex::new(0.0, 0.0); freq_bins],
            ifft_out: vec![0.0; win_len],
            ola_buf: vec![0.0; win_len],
            r2c_scratch,
            c2r_scratch,
        }
    }

    #[allow(dead_code)]
    pub fn win_len(&self) -> usize {
        self.win_len
    }

    pub fn hop_size(&self) -> usize {
        self.hop_size
    }

    pub fn freq_bins(&self) -> usize {
        self.freq_bins
    }

    pub fn reset(&mut self) {
        self.in_window.fill(0.0);
        self.ola_buf.fill(0.0);
    }

    /// Analyze one hop of `hop_size` samples into interleaved `[re, im]` pairs (`freq_bins * 2`).
    pub fn analyze_hop(&mut self, hop_in: &[f32], spec_ri_out: &mut [f32]) {
        debug_assert_eq!(hop_in.len(), self.hop_size);
        debug_assert_eq!(spec_ri_out.len(), self.freq_bins * 2);

        // Shift analysis window by one hop
        self.in_window.copy_within(self.hop_size.., 0);
        self.in_window[self.hop_size..].copy_from_slice(hop_in);

        for i in 0..self.win_len {
            self.fft_in[i] = self.in_window[i] * self.window[i];
        }
        let _ = self.r2c.process_with_scratch(
            &mut self.fft_in,
            &mut self.fft_spec,
            &mut self.r2c_scratch,
        );
        for (i, c) in self.fft_spec.iter().enumerate() {
            spec_ri_out[i * 2] = c.re;
            spec_ri_out[i * 2 + 1] = c.im;
        }
    }

    /// Synthesize one hop of `hop_size` samples from interleaved `[re, im]` pairs (`freq_bins * 2`).
    pub fn synthesize_hop(&mut self, spec_ri_in: &[f32], hop_out: &mut [f32]) {
        debug_assert_eq!(spec_ri_in.len(), self.freq_bins * 2);
        debug_assert_eq!(hop_out.len(), self.hop_size);

        for i in 0..self.freq_bins {
            self.fft_spec[i] = Complex::new(spec_ri_in[i * 2], spec_ri_in[i * 2 + 1]);
        }
        // `realfft` requires DC and Nyquist bins to have zero imaginary component
        self.fft_spec[0].im = 0.0;
        self.fft_spec[self.freq_bins - 1].im = 0.0;

        let _ = self.c2r.process_with_scratch(
            &mut self.fft_spec,
            &mut self.ifft_out,
            &mut self.c2r_scratch,
        );

        let inv_n = 1.0 / (self.win_len as f32);
        for i in 0..self.win_len {
            self.ola_buf[i] += self.ifft_out[i] * inv_n * self.window[i];
        }
        hop_out.copy_from_slice(&self.ola_buf[..self.hop_size]);
        self.ola_buf.copy_within(self.hop_size.., 0);
        self.ola_buf[self.hop_size..].fill(0.0);
    }
}

#[cfg(feature = "dpdfnet")]
mod runtime {
    use super::*;
    use tract_onnx::prelude::*;

    type DpdfPlan = Arc<tract_onnx::prelude::RunnableModel<TypedFact, Box<dyn TypedOp>>>;
    type DpdfState = tract_onnx::tract_core::plan::SimpleState<TypedFact, Box<dyn TypedOp>>;

    pub struct DpdfNetEngine {
        #[allow(dead_code)]
        pub model_id: String,
        pub model_sr: u32,
        exec_state: DpdfState,
        init_state: Vec<f32>,
        state: Vec<f32>,
        stft: CausalStft,
        spec_in_buf: Vec<f32>,
        down_resampler: Option<SincFixedIn<f32>>,
        up_resampler: Option<SincFixedIn<f32>>,
        down_in_buf: Vec<Vec<f32>>,
        down_out_buf: Vec<Vec<f32>>,
        up_in_buf: Vec<Vec<f32>>,
        up_out_buf: Vec<Vec<f32>>,
        in_16k_queue: Vec<f32>,
        out_48k_queue: Vec<f32>,
    }

    impl DpdfNetEngine {
        pub fn load(model_id: &str, onnx_path: &Path) -> Result<Self, String> {
            let info = model_info(model_id);
            let onnx = tract_onnx::onnx();
            let proto = onnx
                .proto_model_for_path(onnx_path)
                .map_err(|e| format!("read ONNX proto {:?} failed: {e}", onnx_path))?;

            let mut meta_map: HashMap<String, String> = HashMap::new();
            for entry in &proto.metadata_props {
                meta_map.insert(entry.key.clone(), entry.value.clone());
            }

            let state_size: usize = meta_map
                .get("state_size")
                .ok_or("missing ONNX metadata: state_size")?
                .parse()
                .map_err(|e| format!("bad state_size: {e}"))?;
            let erb_norm_size: usize = meta_map
                .get("erb_norm_state_size")
                .ok_or("missing ONNX metadata: erb_norm_state_size")?
                .parse()
                .map_err(|e| format!("bad erb_norm_state_size: {e}"))?;
            let spec_norm_size: usize = meta_map
                .get("spec_norm_state_size")
                .ok_or("missing ONNX metadata: spec_norm_state_size")?
                .parse()
                .map_err(|e| format!("bad spec_norm_state_size: {e}"))?;
            let parse_csv = |key: &str| -> Result<Vec<f32>, String> {
                let raw = meta_map
                    .get(key)
                    .ok_or_else(|| format!("missing ONNX metadata: {key}"))?;
                raw.split(',')
                    .map(|s| {
                        s.trim()
                            .parse::<f32>()
                            .map_err(|e| format!("bad float in {key}: {e}"))
                    })
                    .collect()
            };
            let erb_init = parse_csv("erb_norm_init")?;
            let spec_init = parse_csv("spec_norm_init")?;

            if erb_init.len() != erb_norm_size
                || spec_init.len() != spec_norm_size
                || erb_norm_size + spec_norm_size > state_size
            {
                return Err("DPDFNet ONNX state metadata dimensions are inconsistent".into());
            }

            let mut init_state = vec![0.0f32; state_size];
            init_state[..erb_norm_size].copy_from_slice(&erb_init);
            init_state[erb_norm_size..erb_norm_size + spec_norm_size].copy_from_slice(&spec_init);

            let win_len = match info.sample_rate {
                48_000 => 960,
                16_000 => 320,
                8_000 => 160,
                other => ((other as f64) * 0.02).round() as usize,
            };
            let stft = CausalStft::new(win_len);
            let freq_bins = stft.freq_bins();

            let plan: DpdfPlan = onnx
                .model_for_proto_model(&proto)
                .map_err(|e| format!("parse ONNX graph failed: {e}"))?
                .with_input_fact(0, f32::fact([1usize, 1, freq_bins, 2]).into())
                .map_err(|e| format!("set spec input fact failed: {e}"))?
                .with_input_fact(1, f32::fact([state_size]).into())
                .map_err(|e| format!("set state input fact failed: {e}"))?
                .into_optimized()
                .map_err(|e| format!("optimize ONNX graph failed: {e}"))?
                .into_runnable()
                .map_err(|e| format!("build runnable plan failed: {e}"))?;
            let exec_state = tract_onnx::tract_core::plan::SimpleState::new(&plan)
                .map_err(|e| format!("spawn DPDFNet execution state failed: {e}"))?;

            let spec_in_buf = vec![0.0f32; freq_bins * 2];

            let (down_resampler, up_resampler) = if info.sample_rate != 48_000 {
                let mk_params = || SincInterpolationParameters {
                    sinc_len: 64,
                    f_cutoff: 0.92,
                    interpolation: SincInterpolationType::Linear,
                    oversampling_factor: 128,
                    window: WindowFunction::BlackmanHarris2,
                };
                let down = SincFixedIn::<f32>::new(
                    info.sample_rate as f64 / 48_000.0,
                    1.0,
                    mk_params(),
                    480,
                    1,
                )
                .map_err(|e| format!("down resampler init failed: {e}"))?;
                let hop = stft.hop_size();
                let up = SincFixedIn::<f32>::new(
                    48_000.0 / info.sample_rate as f64,
                    1.0,
                    mk_params(),
                    hop,
                    1,
                )
                .map_err(|e| format!("up resampler init failed: {e}"))?;
                (Some(down), Some(up))
            } else {
                (None, None)
            };

            let down_out_cap = down_resampler
                .as_ref()
                .map(|r| r.output_frames_max())
                .unwrap_or(0);
            let up_out_cap = up_resampler
                .as_ref()
                .map(|r| r.output_frames_max())
                .unwrap_or(0);
            let hop = stft.hop_size();

            Ok(Self {
                model_id: info.id.to_string(),
                model_sr: info.sample_rate,
                exec_state,
                state: init_state.clone(),
                init_state,
                stft,
                spec_in_buf,
                down_resampler,
                up_resampler,
                down_in_buf: vec![vec![0.0; 480]],
                down_out_buf: vec![vec![0.0; down_out_cap]],
                up_in_buf: vec![vec![0.0; hop]],
                up_out_buf: vec![vec![0.0; up_out_cap]],
                in_16k_queue: Vec::with_capacity(hop * 4),
                out_48k_queue: Vec::with_capacity(480 * 4),
            })
        }

        pub fn reset(&mut self) {
            self.state.copy_from_slice(&self.init_state);
            self.stft.reset();
            self.in_16k_queue.clear();
            self.out_48k_queue.clear();
            if let Some(r) = self.down_resampler.as_mut() {
                r.reset();
            }
            if let Some(r) = self.up_resampler.as_mut() {
                r.reset();
            }
        }

        fn run_native_hop(&mut self, hop_in: &[f32], hop_out: &mut [f32]) -> Result<(), String> {
            let freq_bins = self.stft.freq_bins();
            self.stft.analyze_hop(hop_in, &mut self.spec_in_buf);

            let spec_tensor = Tensor::from_shape(&[1, 1, freq_bins, 2], &self.spec_in_buf)
                .map_err(|e| format!("spec tensor failed: {e}"))?;
            let state_tensor = Tensor::from_shape(&[self.state.len()], &self.state)
                .map_err(|e| format!("state tensor failed: {e}"))?;

            let outputs = self
                .exec_state
                .run(tvec!(spec_tensor.into(), state_tensor.into()))
                .map_err(|e| format!("tract inference failed: {e}"))?;

            if outputs.len() < 2 {
                return Err("expected 2 outputs from DPDFNet graph".into());
            }
            let spec_view = outputs[0]
                .to_plain_array_view::<f32>()
                .map_err(|e| format!("extract spec_e failed: {e}"))?;
            let state_view = outputs[1]
                .to_plain_array_view::<f32>()
                .map_err(|e| format!("extract state_out failed: {e}"))?;
            let spec_out = spec_view
                .as_slice()
                .ok_or("non-contiguous spec_e output")?;
            let state_out = state_view
                .as_slice()
                .ok_or("non-contiguous state_out output")?;

            if spec_out.len() != freq_bins * 2 || state_out.len() != self.state.len() {
                return Err("unexpected DPDFNet output tensor shape".into());
            }
            self.state.copy_from_slice(state_out);
            self.stft.synthesize_hop(spec_out, hop_out);
            Ok(())
        }

        /// Process one 10 ms frame at 48 kHz (`480` mono `f32` samples in `[-1.0, 1.0]`).
        /// Returns elapsed wall-clock processing time for real-time budget telemetry.
        pub fn process_frame_48k(
            &mut self,
            in_480: &[f32; 480],
            out_480: &mut [f32; 480],
        ) -> Result<Duration, String> {
            let t0 = Instant::now();
            if self.model_sr == 48_000 {
                self.run_native_hop(in_480, out_480)?;
                return Ok(t0.elapsed());
            }

            // Resample 48 kHz (480) -> model_sr (e.g. 160), run DPDFNet hops, resample back -> 48 kHz (480)
            self.down_in_buf[0].copy_from_slice(in_480);
            let (_, down_len) = self
                .down_resampler
                .as_mut()
                .ok_or("missing down_resampler")?
                .process_into_buffer(&self.down_in_buf, &mut self.down_out_buf, None)
                .map_err(|e| format!("down resample failed: {e}"))?;
            self.in_16k_queue
                .extend_from_slice(&self.down_out_buf[0][..down_len]);

            let hop = self.stft.hop_size();
            let mut hop_in = vec![0.0f32; hop];
            let mut hop_out = vec![0.0f32; hop];
            while self.in_16k_queue.len() >= hop {
                hop_in.copy_from_slice(&self.in_16k_queue[..hop]);
                self.in_16k_queue.drain(..hop);
                self.run_native_hop(&hop_in, &mut hop_out)?;

                self.up_in_buf[0].copy_from_slice(&hop_out);
                let (_, up_len) = self
                    .up_resampler
                    .as_mut()
                    .ok_or("missing up_resampler")?
                    .process_into_buffer(&self.up_in_buf, &mut self.up_out_buf, None)
                    .map_err(|e| format!("up resample failed: {e}"))?;
                self.out_48k_queue
                    .extend_from_slice(&self.up_out_buf[0][..up_len]);
            }

            if self.out_48k_queue.len() >= 480 {
                out_480.copy_from_slice(&self.out_48k_queue[..480]);
                self.out_48k_queue.drain(..480);
            } else {
                let avail = self.out_48k_queue.len();
                out_480[..avail].copy_from_slice(&self.out_48k_queue[..avail]);
                out_480[avail..].fill(0.0);
                self.out_48k_queue.clear();
            }
            Ok(t0.elapsed())
        }
    }
}

#[cfg(feature = "dpdfnet")]
pub use runtime::DpdfNetEngine;

#[cfg(not(feature = "dpdfnet"))]
pub struct DpdfNetEngine {
    pub model_id: String,
    pub model_sr: u32,
}

#[cfg(not(feature = "dpdfnet"))]
impl DpdfNetEngine {
    pub fn load(_model_id: &str, _onnx_path: &Path) -> Result<Self, String> {
        Err("Built without `dpdfnet` Cargo feature".into())
    }
    pub fn reset(&mut self) {}
    pub fn process_frame_48k(
        &mut self,
        _in_480: &[f32; 480],
        _out_480: &mut [f32; 480],
    ) -> Result<Duration, String> {
        Err("Built without `dpdfnet` Cargo feature".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vorbis_window_satisfies_cola_at_half_overlap() {
        for n in [160usize, 320, 960] {
            let w = vorbis_window(n);
            let half = n / 2;
            for i in 0..half {
                let sum = w[i] * w[i] + w[i + half] * w[i + half];
                assert!(
                    (sum - 1.0).abs() < 1e-5,
                    "Vorbis COLA violated for n={n} at i={i}: {sum}"
                );
            }
        }
    }

    #[test]
    fn causal_stft_istft_identity_reconstructs_signal_for_960_and_320() {
        for win_len in [960usize, 320] {
            let hop = win_len / 2;
            let mut stft = CausalStft::new(win_len);
            let mut spec = vec![0.0f32; stft.freq_bins() * 2];
            let total = hop * 12;
            let input: Vec<f32> = (0..total)
                .map(|i| {
                    let t = i as f32 / 48_000.0;
                    0.5 * (2.0 * std::f32::consts::PI * 440.0 * t).sin()
                        + 0.25 * (2.0 * std::f32::consts::PI * 1320.0 * t).cos()
                })
                .collect();
            let mut output = vec![0.0f32; total];

            for frame_idx in 0..12 {
                let off = frame_idx * hop;
                stft.analyze_hop(&input[off..off + hop], &mut spec);
                stft.synthesize_hop(&spec, &mut output[off..off + hop]);
            }

            // Causal STFT has exactly 1-hop (hop samples) delay between analysis & OLA output.
            let mut max_err = 0.0f32;
            for i in hop..(total - hop) {
                let err = (output[i] - input[i - hop]).abs();
                if err > max_err {
                    max_err = err;
                }
            }
            assert!(
                max_err < 1e-4,
                "Causal STFT/ISTFT identity error too large for win_len={win_len}: {max_err}"
            );
        }
    }

    #[test]
    #[ignore = "downloads official 10MB dpdfnet2_48khz_hr.onnx from HuggingFace and benchmarks real tract-onnx inference"]
    fn dpdfnet_live_onnx_inference_smoke_test() {
        let info = model_info(DEFAULT_DPDFNET_MODEL);
        let path = if is_model_downloaded(info.id) {
            model_path(info.id)
        } else {
            download_model_blocking(info, |_, _| {}).expect("download dpdfnet2_48khz_hr.onnx")
        };
        let mut engine = DpdfNetEngine::load(info.id, &path).expect("load DpdfNetEngine");
        let mut out = [0.0f32; 480];

        // 1. Verify steady broadband noise is heavily attenuated
        let mut noise_in_sq = 0.0f64;
        let mut noise_out_sq = 0.0f64;
        for f in 0..25usize {
            let mut inp = [0.0f32; 480];
            for i in 0..480 {
                let n = (((f * 480 + i) as u32)
                    .wrapping_mul(1664525)
                    .wrapping_add(1013904223) as f32
                    / u32::MAX as f32
                    - 0.5)
                    * 0.12;
                inp[i] = n;
            }
            engine.process_frame_48k(&inp, &mut out).expect("noise hop");
            assert!(out.iter().all(|v| v.is_finite()));
            if f >= 10 {
                noise_in_sq += inp.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>();
                noise_out_sq += out.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>();
            }
        }
        let noise_reduction_db = 10.0 * (noise_in_sq / noise_out_sq.max(1e-12)).log10();

        // 2. Verify real speech (from /tmp/tawks_dpdf_test.wav if present, else synthetic) passes through cleanly
        engine.reset();
        let mut speech_samples: Vec<f32> = Vec::new();
        if let Ok(bytes) = std::fs::read("/tmp/tawks_dpdf_test.wav") {
            if bytes.len() > 44 {
                for chunk in bytes[44..].chunks_exact(2) {
                    let s = i16::from_le_bytes([chunk[0], chunk[1]]);
                    speech_samples.push(s as f32 / 32768.0);
                }
            }
        }
        if speech_samples.is_empty() {
            for idx in 0..(480 * 40) {
                let t = idx as f32 / 48_000.0;
                let f0 = 155.0 + 18.0 * (2.0 * std::f32::consts::PI * 3.5 * t).sin();
                let env = 0.5 + 0.5 * (2.0 * std::f32::consts::PI * 4.0 * t).sin();
                let mut sig = 0.0f32;
                for h in 1..=18 {
                    let freq = f0 * h as f32;
                    let g1 = (-((freq - 700.0) / 180.0).powi(2)).exp();
                    let g2 = 0.7 * (-((freq - 1250.0) / 220.0).powi(2)).exp();
                    sig += (g1 + g2) * (2.0 * std::f32::consts::PI * freq * t).sin();
                }
                speech_samples.push((sig * 0.08 * env).clamp(-0.9, 0.9));
            }
        }
        let frames = (speech_samples.len() / 480).min(120);
        let mut total_ms = 0.0f64;
        let mut speech_in_peak = 0.0f32;
        let mut speech_peak = 0.0f32;
        for f in 0..frames {
            let mut inp = [0.0f32; 480];
            inp.copy_from_slice(&speech_samples[f * 480..(f + 1) * 480]);
            for &v in &inp {
                speech_in_peak = speech_in_peak.max(v.abs());
            }
            let elapsed = engine
                .process_frame_48k(&inp, &mut out)
                .expect("speech hop");
            assert!(out.iter().all(|v| v.is_finite()));
            for &v in &out {
                speech_peak = speech_peak.max(v.abs());
            }
            if f >= 5 {
                total_ms += elapsed.as_secs_f64() * 1000.0;
            }
        }
        let avg_ms = total_ms / (frames.saturating_sub(5).max(1)) as f64;
        eprintln!(
            "[dpdfnet smoke] {} avg={:.2} ms / 10ms frame (RTF={:.3}), noise_reduction={:.1} dB, in_peak={:.4}, out_peak={:.4}",
            info.label,
            avg_ms,
            avg_ms / 10.0,
            noise_reduction_db,
            speech_in_peak,
            speech_peak
        );
        assert!(
            noise_reduction_db > 15.0,
            "Expected >15 dB broadband noise attenuation, got {noise_reduction_db:.1} dB"
        );
        assert!(
            speech_peak > 0.05,
            "Expected real speech to pass through cleanly, got out_peak={speech_peak:.5} (in_peak={speech_in_peak:.4})"
        );
    }
}
