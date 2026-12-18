//! Native Tawkathon desktop installer, updater, and launcher.
//!
//! 100% compatible with the Tauri desktop app's `tawkathon.rs`, `tawkathon_install.rs`,
//! and `tawkathon_process.rs`:
//! - Shares the exact same installation root (`<data_dir>/app.tawks/tawkathon/releases/...`)
//!   so an install performed by either Forma or Tauri is detected and launched immediately.
//! - Verifies SHA-256 checksums for both downloaded archives and the installed executable.
//! - Refreshes the workflow pass via `games.party.join`, exchanges it at `/party/native-pass`
//!   for a 60s single-use `native-*` ticket, and pipes `LaunchSession` JSON ONLY over child stdin
//!   (`tawkathon-native --tawks-stdin`), never CLI arguments or disk.

use forma_core::{
    create_effect, create_signal, el_col, el_icon, el_row, el_text, on_cleanup, post_ui_task,
    spawn_bg, with_ui, Align, Color, Corners, Edges, Justify, NodeId, Overflow, Size, StylePatch,
    StyleRule, StyleSheet, VariantBlock,
};
use forma_workflow::WorkflowResource;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const MANIFEST_URL: &str = "https://cdn.tawks.app/downloads/tawkathon/latest.json";
const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;
const MAX_UNPACKED: u64 = 2 * 1024 * 1024 * 1024;

// ── Release manifest & local installation tracking ──

#[derive(Clone, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    pub version: String,
    pub platforms: BTreeMap<String, Artifact>,
}

#[derive(Clone, Deserialize)]
pub struct Artifact {
    pub url: String,
    pub sha256: String,
    pub executable: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Installed {
    pub version: String,
    pub target: String,
    pub sha256: String,
    pub executable: String,
    pub executable_sha256: String,
    pub installed_at: u128,
}

#[derive(Clone, Debug, Default)]
pub struct NativeStatus {
    pub supported: bool,
    pub installed_version: Option<String>,
    pub available_version: Option<String>,
    pub download_url: Option<String>,
    pub update_available: bool,
    pub running: bool,
    pub running_match_id: Option<String>,
    pub release_error: Option<String>,
}

/// Phase of an in-app Tawkathon download / update operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallPhase {
    FetchingManifest,
    Downloading,
    Verifying,
    Extracting,
    Finalizing,
    Done,
}

/// Live progress snapshot reported while Forma Tawks downloads and installs Tawkathon.
#[derive(Clone, Debug, PartialEq)]
pub struct InstallProgress {
    pub phase: InstallPhase,
    pub version: Option<String>,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub bytes_per_sec: f64,
    pub files_done: usize,
    pub files_total: usize,
}

impl InstallProgress {
    pub fn fetching() -> Self {
        Self {
            phase: InstallPhase::FetchingManifest,
            version: None,
            bytes_done: 0,
            bytes_total: None,
            bytes_per_sec: 0.0,
            files_done: 0,
            files_total: 0,
        }
    }

    /// Overall installation progress in `0.0..=100.0`.
    pub fn percent(&self) -> f32 {
        match self.phase {
            InstallPhase::FetchingManifest => 3.0,
            InstallPhase::Downloading => match self.bytes_total {
                Some(total) if total > 0 => {
                    5.0 + 77.0 * (self.bytes_done as f32 / total as f32).clamp(0.0, 1.0)
                }
                _ => (5.0 + (self.bytes_done as f32 / (120.0 * 1024.0 * 1024.0)) * 75.0)
                    .min(80.0),
            },
            InstallPhase::Verifying => 85.0,
            InstallPhase::Extracting => {
                if self.files_total > 0 {
                    86.0 + 12.0 * (self.files_done as f32 / self.files_total as f32).clamp(0.0, 1.0)
                } else {
                    92.0
                }
            }
            InstallPhase::Finalizing => 99.0,
            InstallPhase::Done => 100.0,
        }
    }

    pub fn format_bytes(bytes: u64) -> String {
        const KB: f64 = 1024.0;
        const MB: f64 = 1024.0 * 1024.0;
        const GB: f64 = 1024.0 * 1024.0 * 1024.0;
        let b = bytes as f64;
        if b >= GB {
            format!("{:.2} GB", b / GB)
        } else if b >= MB {
            format!("{:.1} MB", b / MB)
        } else if b >= KB {
            format!("{:.0} KB", b / KB)
        } else {
            format!("{bytes} B")
        }
    }

    pub fn format_eta(remaining_bytes: u64, bps: f64) -> Option<String> {
        if bps < 1024.0 {
            return None;
        }
        let secs = (remaining_bytes as f64 / bps).ceil() as u64;
        if secs < 60 {
            Some(format!("~{secs}s left"))
        } else {
            Some(format!("~{}m {:02}s left", secs / 60, secs % 60))
        }
    }

    pub fn phase_label(&self) -> String {
        match self.phase {
            InstallPhase::FetchingManifest => "Fetching release manifest…".into(),
            InstallPhase::Downloading => match self.version.as_deref() {
                Some(v) => format!("Downloading Tawkathon v{v}…"),
                None => "Downloading Tawkathon…".into(),
            },
            InstallPhase::Verifying => "Verifying SHA-256 checksum…".into(),
            InstallPhase::Extracting => {
                if self.files_total > 0 {
                    format!("Extracting files ({}/{})…", self.files_done, self.files_total)
                } else {
                    "Extracting game files…".into()
                }
            }
            InstallPhase::Finalizing => "Finalizing installation…".into(),
            InstallPhase::Done => match self.version.as_deref() {
                Some(v) => format!("Tawkathon v{v} installed"),
                None => "Tawkathon installed".into(),
            },
        }
    }

    pub fn detail_left(&self) -> String {
        match self.phase {
            InstallPhase::FetchingManifest => "Connecting to cdn.tawks.app…".into(),
            InstallPhase::Downloading => match self.bytes_total {
                Some(t) if t > 0 => format!(
                    "{} / {}",
                    Self::format_bytes(self.bytes_done),
                    Self::format_bytes(t)
                ),
                _ => Self::format_bytes(self.bytes_done),
            },
            InstallPhase::Verifying => "Checking archive & binary integrity…".into(),
            InstallPhase::Extracting => {
                if self.files_total > 0 {
                    format!("{} of {} files unpacked", self.files_done, self.files_total)
                } else {
                    "Unpacking archive…".into()
                }
            }
            InstallPhase::Finalizing => "Activating release…".into(),
            InstallPhase::Done => "SHA-256 verified · Ready to launch".into(),
        }
    }

    pub fn detail_right(&self) -> String {
        match self.phase {
            InstallPhase::Downloading => {
                if self.bytes_per_sec >= 1024.0 {
                    let speed = format!("{}/s", Self::format_bytes(self.bytes_per_sec as u64));
                    if let Some(eta) = self
                        .bytes_total
                        .and_then(|t| Self::format_eta(t.saturating_sub(self.bytes_done), self.bytes_per_sec))
                    {
                        format!("{speed} · {eta}")
                    } else {
                        speed
                    }
                } else {
                    "Starting download…".into()
                }
            }
            _ => String::new(),
        }
    }
}

static ACTIVE_PROGRESS: OnceLock<Mutex<Option<InstallProgress>>> = OnceLock::new();
static ACTIVE_CANCEL: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();

pub fn active_install_progress() -> Option<InstallProgress> {
    ACTIVE_PROGRESS
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
}

pub fn cancel_active_install() {
    if let Ok(g) = ACTIVE_CANCEL.get_or_init(|| Mutex::new(None)).lock() {
        if let Some(flag) = g.as_ref() {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

fn set_active_progress(p: Option<InstallProgress>) {
    if let Ok(mut g) = ACTIVE_PROGRESS.get_or_init(|| Mutex::new(None)).lock() {
        *g = p;
    }
}

fn set_active_cancel(flag: Option<Arc<AtomicBool>>) {
    if let Ok(mut g) = ACTIVE_CANCEL.get_or_init(|| Mutex::new(None)).lock() {
        *g = flag;
    }
}

// ── Process tracking ──

static OPERATION: Mutex<()> = Mutex::new(());

struct RunningGame {
    child: Child,
    match_id: String,
}

static GAME: OnceLock<Mutex<Option<RunningGame>>> = OnceLock::new();

fn game_slot() -> &'static Mutex<Option<RunningGame>> {
    GAME.get_or_init(|| Mutex::new(None))
}

fn active_match(slot: &mut Option<RunningGame>) -> Option<String> {
    match slot.as_mut().map(|g| g.child.try_wait()) {
        Some(Ok(None)) => slot.as_ref().map(|g| g.match_id.clone()),
        _ => {
            *slot = None;
            None
        }
    }
}

pub fn running_match_id() -> Option<String> {
    let mut guard = game_slot().lock().ok()?;
    active_match(&mut guard)
}

/// Shared Tawks desktop data dir (`~/.local/share/app.tawks/snowdrift` on Linux) so
/// Forma and Tauri seamlessly detect and launch the same verified Snowdrift install.
pub fn tawkathon_root() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() {
                return Ok(PathBuf::from(trimmed).join("app.tawks").join("snowdrift"));
            }
        }
        let home = std::env::var("HOME")
            .map_err(|_| "Could not find home directory for Snowdrift.".to_string())?;
        Ok(PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("app.tawks")
            .join("snowdrift"))
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME")
            .map_err(|_| "Could not find home directory for Snowdrift.".to_string())?;
        Ok(PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("app.tawks")
            .join("snowdrift"))
    }
    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var("APPDATA")
            .map_err(|_| "Could not find APPDATA directory for Snowdrift.".to_string())?;
        Ok(PathBuf::from(appdata).join("app.tawks").join("snowdrift"))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Err("Snowdrift is not supported on this platform yet.".into())
    }
}

fn legacy_tawkathon_root() -> Option<PathBuf> {
    tawkathon_root()
        .ok()
        .and_then(|p| p.parent().map(|parent| parent.join("tawkathon")))
}

fn find_local_dev_binary() -> Option<(PathBuf, PathBuf)> {
    let mut candidates: Vec<(PathBuf, PathBuf)> = Vec::new();
    if let Ok(env_bin) = std::env::var("TAWKATHON_LOCAL_BIN") {
        let p = PathBuf::from(env_bin);
        let wd = std::env::var("TAWKATHON_ASSETS_DIR")
            .map(PathBuf::from)
            .ok()
            .and_then(|a| a.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| p.parent().map(|d| d.to_path_buf()).unwrap_or_default());
        candidates.push((p, wd));
    }
    if let Some(repo_root) = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
    {
        let bin_name = if cfg!(target_os = "windows") {
            "tawkathon-native.exe"
        } else {
            "tawkathon-native"
        };
        let work_dir = repo_root.join("apps/tawkathon-native");
        candidates.push((repo_root.join("target/release").join(bin_name), work_dir.clone()));
        candidates.push((repo_root.join("target/debug").join(bin_name), work_dir));
    }
    for (p, wd) in candidates {
        if p.is_file() {
            let dir = if wd.is_dir() {
                wd
            } else {
                p.parent().map(Path::to_path_buf).unwrap_or_default()
            };
            return Some((dir, p));
        }
    }
    None
}

pub fn target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-gnu"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        ("windows", "aarch64") => Some("aarch64-pc-windows-msvc"),
        _ => None,
    }
}

fn executable(target: &str) -> &'static str {
    if target.contains("windows") {
        "tawkathon-native.exe"
    } else {
        "tawkathon-native"
    }
}

fn valid_version(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && value.as_bytes()[0].is_ascii_digit()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
        && !value.contains("..")
}

fn valid_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub fn artifact(manifest: &Manifest, target: &str) -> Result<Artifact, String> {
    if manifest.schema_version != 1 || !valid_version(&manifest.version) {
        return Err("The Tawkathon release manifest is invalid.".into());
    }
    let asset = manifest
        .platforms
        .get(target)
        .ok_or("Tawkathon is not released for this platform yet.")?;
    let expected = format!(
        "https://cdn.tawks.app/downloads/tawkathon/{}/{target}.zip",
        manifest.version
    );
    if asset.url != expected || asset.executable != executable(target) || !valid_hash(&asset.sha256)
    {
        return Err("The Tawkathon artifact metadata is invalid.".into());
    }
    Ok(asset.clone())
}

fn http_agent(read_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(read_secs))
        .build()
}

pub fn fetch_manifest() -> Result<Manifest, String> {
    let response = http_agent(15)
        .get(MANIFEST_URL)
        .set("Cache-Control", "no-cache")
        .set("Pragma", "no-cache")
        .call()
        .map_err(|_| {
            "Could not check for Tawkathon releases. Try again when connected.".to_string()
        })?;
    let mut data = Vec::new();
    response
        .into_reader()
        .take(1024 * 1024 + 1)
        .read_to_end(&mut data)
        .map_err(|_| "Could not read the Tawkathon release manifest.".to_string())?;
    if data.len() > 1024 * 1024 {
        return Err("The Tawkathon release manifest is too large.".into());
    }
    serde_json::from_slice(&data).map_err(|_| "The Tawkathon release manifest is invalid.".into())
}

fn digest(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|_| "Could not read the installed game.")?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buffer)
            .map_err(|_| "Could not verify the installed game.")?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    let bytes = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

fn regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.is_file() && !m.file_type().is_symlink())
        .unwrap_or(false)
}

fn directory(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.is_dir() && !m.file_type().is_symlink())
        .unwrap_or(false)
}

fn release_name(installed: &Installed) -> String {
    format!(
        "{}-{}-{}",
        installed.version, installed.sha256, installed.installed_at
    )
}

pub fn latest_installed(root: &Path, target: &str) -> Option<(PathBuf, Installed)> {
    let releases = root.join("releases");
    if !directory(&releases) {
        return None;
    }
    fs::read_dir(releases)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let dir = entry.path();
            if !directory(&dir) || !regular_file(&dir.join("installed.json")) {
                return None;
            }
            let data = fs::read(dir.join("installed.json")).ok()?;
            if data.len() > 4096 {
                return None;
            }
            let installed: Installed = serde_json::from_slice(&data).ok()?;
            if installed.target != target
                || !valid_version(&installed.version)
                || !valid_hash(&installed.sha256)
                || !valid_hash(&installed.executable_sha256)
                || installed.executable != executable(target)
                || entry.file_name().to_str()? != release_name(&installed)
                || !regular_file(&dir.join(&installed.executable))
            {
                return None;
            }
            Some((dir, installed))
        })
        .max_by_key(|(_, installed)| installed.installed_at)
}

fn safe_archive_path(name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.contains('\\') || name.contains(':') || name.contains('\0') {
        return Err("The game archive contains an unsafe path.".into());
    }
    let path = Path::new(name);
    if path.is_absolute()
        || path
            .components()
            .any(|p| !matches!(p, Component::Normal(_)))
    {
        return Err("The game archive contains an unsafe path.".into());
    }
    Ok(path.to_owned())
}

fn extract_with_progress<F>(
    archive: &Path,
    destination: &Path,
    version: &str,
    cancel: &AtomicBool,
    on_progress: &mut F,
) -> Result<(), String>
where
    F: FnMut(InstallProgress),
{
    let file = fs::File::open(archive).map_err(|_| "Could not open the game download.")?;
    let mut zip =
        zip::ZipArchive::new(file).map_err(|_| "The game download is not a valid ZIP archive.")?;
    if zip.len() > 20000 {
        return Err("The game archive contains too many files.".into());
    }
    let files_total = zip.len();
    let mut total = 0u64;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    for index in 0..files_total {
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled.".into());
        }
        let mut entry = zip
            .by_index(index)
            .map_err(|_| "Could not read the game archive.")?;
        let relative = safe_archive_path(entry.name().trim_end_matches('/'))?;
        if relative == Path::new("installed.json") {
            return Err("The game archive contains a reserved file.".into());
        }
        if let Some(mode) = entry.unix_mode() {
            let kind = mode & 0o170000;
            if kind != 0 && kind != 0o100000 && kind != 0o040000 {
                return Err("The game archive contains a link or special file.".into());
            }
        }
        total = total
            .checked_add(entry.size())
            .ok_or("The game archive is too large.")?;
        if total > MAX_UNPACKED {
            return Err("The game archive is too large.".into());
        }
        let path = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(path).map_err(|_| "Could not create a game directory.")?;
        } else {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|_| "Could not create a game directory.")?;
            }
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|_| "The game archive contains conflicting files.")?;
            let expected = entry.size();
            let copied = io::copy(&mut entry.by_ref().take(expected + 1), &mut output)
                .map_err(|_| "Could not unpack the game.")?;
            if copied != expected {
                return Err("The game archive has an invalid file size.".into());
            }
            output
                .sync_all()
                .map_err(|_| "Could not save the game files.")?;
        }
        let files_done = index + 1;
        if files_done == files_total || last_emit.elapsed() >= Duration::from_millis(65) {
            last_emit = Instant::now();
            let p = InstallProgress {
                phase: InstallPhase::Extracting,
                version: Some(version.to_string()),
                bytes_done: 0,
                bytes_total: None,
                bytes_per_sec: 0.0,
                files_done,
                files_total,
            };
            set_active_progress(Some(p.clone()));
            on_progress(p);
        }
    }
    Ok(())
}

fn timestamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn install(root: &Path, manifest: &Manifest, target: &str) -> Result<Installed, String> {
    let cancel = AtomicBool::new(false);
    install_with_progress(root, manifest, target, &cancel, |_| {})
}

pub fn install_with_progress<F>(
    root: &Path,
    manifest: &Manifest,
    target: &str,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<Installed, String>
where
    F: FnMut(InstallProgress),
{
    let asset = artifact(manifest, target)?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Download cancelled.".into());
    }
    fs::create_dir_all(root)
        .map_err(|_| "Could not create the Tawkathon installation directory.")?;
    if !directory(root) {
        return Err("The Tawkathon installation directory is unsafe.".into());
    }
    let stage = Staging(root.join(format!(".install-{}-{}", std::process::id(), timestamp())));
    fs::create_dir(&stage.0).map_err(|_| "Could not prepare the Tawkathon download.")?;
    let archive = stage.0.join("download.zip");
    let response = http_agent(300)
        .get(&asset.url)
        .call()
        .map_err(|_| "Could not download Tawkathon. Check your connection and try again.")?;
    let total_len = response
        .header("content-length")
        .and_then(|v| v.parse::<u64>().ok());
    if let Some(len) = total_len {
        if len > MAX_ARCHIVE {
            return Err("The Tawkathon download is too large.".into());
        }
    }

    let emit = |on_progress: &mut F, p: InstallProgress| {
        set_active_progress(Some(p.clone()));
        on_progress(p);
    };

    emit(
        &mut on_progress,
        InstallProgress {
            phase: InstallPhase::Downloading,
            version: Some(manifest.version.clone()),
            bytes_done: 0,
            bytes_total: total_len,
            bytes_per_sec: 0.0,
            files_done: 0,
            files_total: 0,
        },
    );

    let mut output =
        fs::File::create(&archive).map_err(|_| "Could not save the Tawkathon download.")?;
    let mut reader = response.into_reader();
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut bytes_done: u64 = 0;
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut last_bytes: u64 = 0;
    let mut ema_bps: f64 = 0.0;

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled.".into());
        }
        let n = reader
            .read(&mut buf)
            .map_err(|_| "The Tawkathon download was interrupted.")?;
        if n == 0 {
            break;
        }
        bytes_done = bytes_done
            .checked_add(n as u64)
            .ok_or("The Tawkathon download is too large.")?;
        if bytes_done > MAX_ARCHIVE {
            return Err("The Tawkathon download is too large.".into());
        }
        output
            .write_all(&buf[..n])
            .map_err(|_| "Could not save the Tawkathon download.")?;
        hasher.update(&buf[..n]);

        let elapsed = last_emit.elapsed();
        if elapsed >= Duration::from_millis(65) {
            let dt = elapsed.as_secs_f64().max(0.001);
            let inst_bps = bytes_done.saturating_sub(last_bytes) as f64 / dt;
            ema_bps = if ema_bps <= 0.0 {
                let overall = bytes_done as f64 / started.elapsed().as_secs_f64().max(0.001);
                overall.max(inst_bps)
            } else {
                ema_bps * 0.72 + inst_bps * 0.28
            };
            last_emit = Instant::now();
            last_bytes = bytes_done;
            emit(
                &mut on_progress,
                InstallProgress {
                    phase: InstallPhase::Downloading,
                    version: Some(manifest.version.clone()),
                    bytes_done,
                    bytes_total: total_len.map(|t| t.max(bytes_done)),
                    bytes_per_sec: ema_bps,
                    files_done: 0,
                    files_total: 0,
                },
            );
        }
    }

    output
        .sync_all()
        .map_err(|_| "Could not save the Tawkathon download.")?;

    emit(
        &mut on_progress,
        InstallProgress {
            phase: InstallPhase::Verifying,
            version: Some(manifest.version.clone()),
            bytes_done,
            bytes_total: Some(total_len.unwrap_or(bytes_done).max(bytes_done)),
            bytes_per_sec: ema_bps,
            files_done: 0,
            files_total: 0,
        },
    );

    let sha_bytes = hasher.finalize();
    let mut computed_hex = String::with_capacity(64);
    for b in sha_bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut computed_hex, "{b:02x}");
    }

    install_archive_with_progress(
        root,
        &archive,
        Some(&computed_hex),
        &stage.0.join("game"),
        manifest,
        target,
        cancel,
        &mut on_progress,
    )
}

#[cfg_attr(not(test), allow(dead_code))]
fn install_archive(
    root: &Path,
    archive: &Path,
    game: &Path,
    manifest: &Manifest,
    target: &str,
) -> Result<Installed, String> {
    let cancel = AtomicBool::new(false);
    let mut noop = |_| {};
    install_archive_with_progress(root, archive, None, game, manifest, target, &cancel, &mut noop)
}

#[allow(clippy::too_many_arguments)]
fn install_archive_with_progress<F>(
    root: &Path,
    archive: &Path,
    precomputed_sha256: Option<&str>,
    game: &Path,
    manifest: &Manifest,
    target: &str,
    cancel: &AtomicBool,
    on_progress: &mut F,
) -> Result<Installed, String>
where
    F: FnMut(InstallProgress),
{
    let asset = artifact(manifest, target)?;
    let archive_sha = match precomputed_sha256 {
        Some(h) => h.to_string(),
        None => digest(archive)?,
    };
    if archive_sha != asset.sha256 {
        return Err("The Tawkathon download failed its security check. Please try again.".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Download cancelled.".into());
    }
    fs::create_dir(game).map_err(|_| "Could not prepare the game files.")?;
    extract_with_progress(archive, game, &manifest.version, cancel, on_progress)?;

    let fin = InstallProgress {
        phase: InstallPhase::Finalizing,
        version: Some(manifest.version.clone()),
        bytes_done: 0,
        bytes_total: None,
        bytes_per_sec: 0.0,
        files_done: 0,
        files_total: 0,
    };
    set_active_progress(Some(fin.clone()));
    on_progress(fin);

    let binary = game.join(&asset.executable);
    if !regular_file(&binary) {
        return Err("The game archive does not contain its executable.".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755))
            .map_err(|_| "Could not make the game executable.")?;
    }
    let installed = Installed {
        version: manifest.version.clone(),
        target: target.to_string(),
        sha256: asset.sha256,
        executable: asset.executable,
        executable_sha256: digest(&binary)?,
        installed_at: timestamp(),
    };
    let mut record = fs::File::create(game.join("installed.json"))
        .map_err(|_| "Could not record the game installation.")?;
    record
        .write_all(
            &serde_json::to_vec(&installed)
                .map_err(|_| "Could not record the game installation.")?,
        )
        .map_err(|_| "Could not record the game installation.")?;
    record
        .sync_all()
        .map_err(|_| "Could not record the game installation.")?;
    drop(record);
    let releases = root.join("releases");
    fs::create_dir_all(&releases).map_err(|_| "Could not prepare the game installation.")?;
    if !directory(&releases) {
        return Err("The game releases directory is unsafe.".into());
    }
    let destination = releases.join(release_name(&installed));
    fs::rename(game, &destination).map_err(|_| {
        "Could not finish installing Tawkathon. Your previous version is still available."
    })?;
    prune_old_releases(&releases, &destination, 1);

    let done = InstallProgress {
        phase: InstallPhase::Done,
        version: Some(manifest.version.clone()),
        bytes_done: 0,
        bytes_total: None,
        bytes_per_sec: 0.0,
        files_done: 0,
        files_total: 0,
    };
    set_active_progress(Some(done.clone()));
    on_progress(done);
    Ok(installed)
}

pub fn prune_old_releases(releases: &Path, keep_current: &Path, keep_previous: usize) {
    let Ok(entries) = fs::read_dir(releases) else {
        return;
    };
    let mut others: Vec<(u128, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let dir = entry.path();
            if dir == keep_current || !directory(&dir) {
                return None;
            }
            let stamp = fs::read(dir.join("installed.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Installed>(&bytes).ok())
                .map(|info| info.installed_at)
                .unwrap_or(0);
            Some((stamp, dir))
        })
        .collect();
    others.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, stale) in others.into_iter().skip(keep_previous) {
        let _ = fs::remove_dir_all(stale);
    }
}

fn latest_installed_any(root: &Path, target: &str) -> Option<(PathBuf, Installed)> {
    let primary = latest_installed(root, target);
    let legacy = legacy_tawkathon_root()
        .filter(|leg| leg != root)
        .and_then(|leg| latest_installed(&leg, target));
    match (primary, legacy) {
        (Some(a), Some(b)) => {
            if a.1.installed_at >= b.1.installed_at {
                Some(a)
            } else {
                Some(b)
            }
        }
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

pub fn verify_binary(dir: &Path, installed: &Installed) -> Result<PathBuf, String> {
    if !directory(dir) || installed.executable != executable(&installed.target) {
        return Err("The Tawkathon installation is invalid.".into());
    }
    let binary = dir.join(&installed.executable);
    if !regular_file(&binary) || digest(&binary)? != installed.executable_sha256 {
        return Err("The Tawkathon installation is damaged. Please reinstall it.".into());
    }
    Ok(binary)
}

pub fn check_status(root: &Path, check_releases: bool) -> NativeStatus {
    let tgt = target();
    let installed = tgt.and_then(|t| latest_installed_any(root, t));
    let explicit_local = std::env::var("TAWKATHON_LOCAL_BIN")
        .ok()
        .is_some_and(|v| Path::new(v.trim()).is_file());
    let local_dev = find_local_dev_binary().is_some();
    let installed_version = installed
        .as_ref()
        .map(|(_, i)| i.version.clone())
        .or_else(|| local_dev.then(|| "dev-local".to_string()));
    let active = running_match_id();
    let mut result = NativeStatus {
        supported: tgt.is_some(),
        installed_version,
        available_version: None,
        download_url: None,
        update_available: false,
        running: active.is_some(),
        running_match_id: active,
        release_error: None,
    };
    if let Some(t) = tgt.filter(|_| check_releases) {
        match fetch_manifest().and_then(|m| artifact(&m, t).map(|a| (m, a))) {
            Ok((manifest, asset)) => {
                store_release_cache(
                    manifest.version.clone(),
                    asset.url.clone(),
                    asset.sha256.clone(),
                );
                result.update_available = match &installed {
                    Some((_, current)) => {
                        current.version != manifest.version || current.sha256 != asset.sha256
                    }
                    // If only an unversioned local dev binary exists (and no explicit override),
                    // treat the verified CDN release as an available update so the client pulls latest.
                    None => local_dev && !explicit_local,
                };
                result.available_version = Some(manifest.version);
                result.download_url = Some(asset.url);
            }
            Err(error) => {
                // If a verified local build is already installed (e.g. macOS Apple Silicon local build
                // before CDN manifest adds the target), keep launching cleanly without a red error banner.
                if installed.is_none() && !local_dev {
                    result.release_error = Some(error);
                }
            }
        }
    }
    result
}

pub fn install_latest() -> Result<NativeStatus, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    install_latest_with_progress(cancel, |_| {})
}

pub fn install_latest_with_progress<F>(
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<NativeStatus, String>
where
    F: FnMut(InstallProgress),
{
    let root = tawkathon_root()?;
    let _op = OPERATION
        .try_lock()
        .map_err(|_| "A Tawkathon operation is already in progress.")?;
    let tgt = target().ok_or("Tawkathon is not supported on this platform yet.")?;

    struct ClearActive;
    impl Drop for ClearActive {
        fn drop(&mut self) {
            set_active_cancel(None);
            set_active_progress(None);
        }
    }
    let _clear = ClearActive;
    set_active_cancel(Some(cancel.clone()));
    let fetching = InstallProgress::fetching();
    set_active_progress(Some(fetching.clone()));
    on_progress(fetching);

    let manifest = fetch_manifest()?;
    let asset = artifact(&manifest, tgt)?;
    install_with_progress(&root, &manifest, tgt, &cancel, on_progress)?;
    let mut st = check_status(&root, false);
    st.available_version = Some(manifest.version);
    st.download_url = Some(asset.url);
    Ok(st)
}

// ── Launch session & stdin handoff (matches apps/tawks/src-tauri/src/tawkathon_process.rs) ──

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PartyPass {
    pub token: String,
    pub ws_url: String,
    pub match_id: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeModelDescriptor {
    pub id: String,
    pub url: String,
    pub report: ModelReport,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ModelReport {
    pub bytes: u64,
    pub vertices: u64,
    pub triangles: u64,
    pub meshes: u64,
    pub textures: u64,
    pub rigged: bool,
    pub playable: bool,
    pub kind: String,
    pub clip_map: BTreeMap<String, Option<String>>,
    pub animations: Vec<ModelAnimation>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ModelAnimation {
    pub name: String,
    pub duration: f64,
}

impl NativeModelDescriptor {
    fn valid(&self) -> bool {
        let report = &self.report;
        let clip_name = |value: &str| {
            !value.is_empty() && value.len() <= 80 && !value.chars().any(char::is_control)
        };
        let clip = |key: &str| report.clip_map.get(key).and_then(|value| value.as_deref());
        !self.id.is_empty()
            && self.id.len() <= 80
            && self
                .id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
            && self.url == format!("https://cdn.tawks.app/party-models/{}.glb", self.id)
            && report.kind == "custom_model"
            && report.rigged
            && report.playable
            && report.bytes > 0
            && report.bytes <= 10 * 1024 * 1024
            && report.vertices <= 60_000
            && report.triangles <= 30_000
            && report.meshes <= 128
            && report.textures <= 8
            && report.clip_map.len() <= 7
            && report.clip_map.iter().all(|(pose, name)| {
                ["idle", "ride", "cheer", "sad", "fall", "sit", "wave"].contains(&pose.as_str())
                    && name.as_deref().map_or(true, clip_name)
            })
            && clip("idle").is_some()
            && clip("ride").is_some()
            && clip("idle") != clip("ride")
            && report.animations.len() <= 32
            && report.animations.iter().all(|animation| {
                clip_name(&animation.name)
                    && animation.duration.is_finite()
                    && (0.0..=86400.0).contains(&animation.duration)
            })
    }
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchSession {
    pub protocol: u8,
    pub pass: PartyPass,
    pub instance_id: String,
    pub workflow_id: String,
    pub user_id: String,
    pub lobby_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<NativeModelDescriptor>,
    /// When true, tells `tawkathon-native` to skip Bevy's start menu and jump straight into the match.
    #[serde(default, skip_serializing_if = "is_false")]
    pub direct_launch: bool,
    /// Optional pre-selected Snowdrift item build order chosen in Forma's Loadout panel.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chosen_build: Vec<u8>,
}

impl LaunchSession {
    pub fn match_id(&self) -> &str {
        &self.pass.match_id
    }

    pub fn validate(&self) -> Result<(), String> {
        let fields = [
            &self.pass.token,
            &self.pass.ws_url,
            &self.pass.match_id,
            &self.instance_id,
            &self.workflow_id,
            &self.user_id,
        ];
        if self.protocol != 1
            || fields
                .iter()
                .any(|s| s.is_empty() || s.len() > 16384 || s.chars().any(char::is_control))
            || self
                .lobby_id
                .as_ref()
                .is_some_and(|s| s.len() > 16384 || s.chars().any(char::is_control))
        {
            return Err("The Tawkathon session is invalid. Rejoin the game and try again.".into());
        }
        if self.models.len() > 8
            || self.models.iter().any(|model| !model.valid())
            || serde_json::to_vec(self)
                .map_err(|_| "The native launch session is invalid.")?
                .len()
                > 65536
        {
            return Err("The uploaded avatar details are invalid. Please try again.".into());
        }
        let parsed = url::Url::parse(&self.pass.ws_url)
            .map_err(|_| "The Tawkathon server address is invalid.")?;
        let local_allowed = cfg!(debug_assertions) || !tawks_net::stack::is_production_api();
        let local = local_allowed
            && matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        let published = parsed.scheme() == "wss"
            && parsed.host_str() == Some("rspc.tawks.app")
            && parsed.port().is_none();
        if (!published && !(local && parsed.scheme() == "ws"))
            || parsed.path() != "/party/ws"
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err("The Tawkathon server address is invalid.".into());
        }
        Ok(())
    }

    /// Exchange the workflow pass for a fresh 60s single-use native ticket via `/party/native-pass`.
    pub fn exchange(mut self) -> Result<Self, String> {
        self.validate()?;
        let mut parsed = url::Url::parse(&self.pass.ws_url)
            .map_err(|_| "The Tawkathon server address is invalid.")?;
        let scheme = if parsed.scheme() == "wss" {
            "https"
        } else {
            "http"
        };
        parsed
            .set_scheme(scheme)
            .map_err(|_| "The Tawkathon server address is invalid.")?;
        parsed.set_path("/party/native-pass");

        let response = http_agent(15)
            .post(parsed.as_str())
            .send_json(json!({
                "token": self.pass.token,
                "user_id": self.user_id,
                "match_id": self.pass.match_id,
            }))
            .map_err(|_| "Could not join Tawkathon. Rejoin the game and try again.".to_string())?;

        #[derive(Deserialize)]
        struct Ticket {
            token: String,
            user_id: String,
            match_id: String,
            expires_at: u64,
        }

        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(32769)
            .read_to_end(&mut bytes)
            .map_err(|_| "Could not read the native game session.".to_string())?;
        if bytes.len() > 32768 {
            return Err("The native game session is invalid.".into());
        }
        let ticket: Ticket =
            serde_json::from_slice(&bytes).map_err(|_| "The native game session is invalid.")?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if ticket.user_id != self.user_id
            || ticket.match_id != self.pass.match_id
            || ticket.expires_at <= now + 5
            || ticket.expires_at > now + 65
            || !ticket.token.starts_with("native-")
            || ticket.token.len() > 128
        {
            return Err("The native game session is invalid or expired. Please try again.".into());
        }
        self.pass.token = ticket.token;
        self.validate()?;
        Ok(self)
    }
}

pub fn spawn_game(
    binary: &Path,
    directory: &Path,
    session: &LaunchSession,
) -> Result<Child, String> {
    session.validate()?;
    let mut command = Command::new(binary);
    command
        .arg("--tawks-stdin")
        .current_dir(directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .spawn()
        .map_err(|_| "Tawkathon could not start. Try reinstalling the game.")?;
    let handed_off = (|| {
        let mut stdin = child.stdin.take().ok_or(())?;
        serde_json::to_writer(&mut stdin, session).map_err(|_| ())?;
        stdin
            .write_all(b"\n")
            .and_then(|_| stdin.flush())
            .map_err(|_| ())
    })();
    if handed_off.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(
            "Could not hand your session to Tawkathon. Rejoin the game and try again.".into(),
        );
    }
    Ok(child)
}

fn parse_party_pass(val: &Value) -> Option<PartyPass> {
    let token = val.get("token")?.as_str()?.to_string();
    let ws_url = val.get("ws_url")?.as_str()?.to_string();
    let match_id = val.get("match_id")?.as_str()?.to_string();
    if token.is_empty() || ws_url.is_empty() || match_id.is_empty() {
        return None;
    }
    Some(PartyPass {
        token,
        ws_url,
        match_id,
    })
}

fn extract_party_pass_from_workflow_json(val: &Value) -> Option<PartyPass> {
    val.get("responses")
        .and_then(|r| r.get("party"))
        .or_else(|| val.get("inputs").and_then(|r| r.get("party")))
        .and_then(parse_party_pass)
}

/// Best-effort fetch of the signed-in user's validated custom GLB avatars for Tawkathon.
fn fetch_user_models(user_id: &str) -> Vec<NativeModelDescriptor> {
    let Some(raw) = tawks_net::stack::rspc_query("party_models_list", None) else {
        return Vec::new();
    };
    let Some(arr) = raw.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        if out.len() >= 8 {
            break;
        }
        if item.get("user_id").and_then(|v| v.as_str()) != Some(user_id) {
            continue;
        }
        let id = item.get("id").and_then(|v| v.as_str()).unwrap_or_default();
        let url = item.get("url").and_then(|v| v.as_str()).unwrap_or_default();
        let Some(report_val) = item.get("report") else {
            continue;
        };
        if let Ok(report) = serde_json::from_value::<ModelReport>(report_val.clone()) {
            let desc = NativeModelDescriptor {
                id: id.to_string(),
                url: url.to_string(),
                report,
            };
            if desc.valid() {
                out.push(desc);
            }
        }
    }
    out
}

pub fn launch_for_workflow(wf: &WorkflowResource) -> Result<NativeStatus, String> {
    let root = tawkathon_root()?;
    let _op = OPERATION
        .try_lock()
        .map_err(|_| "A Tawkathon operation is already in progress.")?;
    if running_match_id().is_some() {
        return Err("Tawkathon is already running. Switch to its window to keep playing.".into());
    }
    let tgt = target().ok_or("Tawkathon is not supported on this platform yet.")?;
    let (dir, installed) =
        latest_installed_any(&root, tgt).ok_or("Install Tawkathon before playing.")?;
    let binary = verify_binary(&dir, &installed)?;

    let lobby_id = wf
        .inputs
        .get("lobby_id")
        .and_then(|v| v.as_str())
        .map(String::from);
    let mut pass = wf.inputs.get("party").and_then(parse_party_pass);
    let mut resolved_user_id = wf.user_id.clone();

    // Refresh pass via `games.party.join` just like `joinNativeTawkathon` in Tauri.
    if !wf.instance_id.is_empty() && !wf.instance_id.starts_with("local-") {
        let prev_token = pass.as_ref().map(|p| p.token.clone());
        let mut payload = std::collections::HashMap::new();
        payload.insert("lobby_id".into(), json!(lobby_id));
        let dispatched = tawks_net::stack::dispatch_live_workflow_action(
            &wf.instance_id,
            "games.party.join",
            &payload,
        );
        if dispatched {
            for delay in [120u64, 200, 300, 450, 600, 800] {
                std::thread::sleep(Duration::from_millis(delay));
                if let Some(updated) = tawks_net::stack::find_workflow(&wf.instance_id) {
                    if let Some(uid) = updated.get("user_id").and_then(|v| v.as_str()) {
                        if !uid.is_empty() {
                            resolved_user_id = uid.to_string();
                        }
                    }
                    if let Some(fresh) = extract_party_pass_from_workflow_json(&updated) {
                        let changed = prev_token.as_deref() != Some(fresh.token.as_str());
                        pass = Some(fresh);
                        if changed {
                            break;
                        }
                    }
                }
            }
        }
    }

    let pass = pass.ok_or(
        "The Tawkathon lobby pass is not ready yet. Rejoin the lobby and try again.".to_string(),
    )?;
    if resolved_user_id.is_empty() {
        resolved_user_id = tawks_net::stack::fetch_whoami()
            .and_then(|v| v.get("id").and_then(|s| s.as_str()).map(String::from))
            .unwrap_or_default();
    }

    let models = fetch_user_models(&resolved_user_id);
    let session = LaunchSession {
        protocol: 1,
        pass,
        instance_id: wf.instance_id.clone(),
        workflow_id: wf.workflow_id.clone(),
        user_id: resolved_user_id,
        lobby_id,
        models,
        direct_launch: false,
        chosen_build: Vec::new(),
    }
    .exchange()?;

    let child = spawn_game(&binary, &dir, &session)?;
    let running = RunningGame {
        child,
        match_id: session.match_id().to_owned(),
    };
    *game_slot()
        .lock()
        .map_err(|_| "Could not track the game process.")? = Some(running);
    Ok(check_status(&root, false))
}

/// Resolve the launchable `tawkathon-native` `(working_dir, binary_path)`.
/// Checks `TAWKATHON_LOCAL_BIN` first, then the verified CDN install under `tawkathon_root()`,
/// and finally a local dev checkout (`home-tawkathon-p1/target/release/tawkathon-native`) if present.
pub fn resolve_launch_binary() -> Result<(PathBuf, PathBuf), String> {
    if let Ok(override_bin) = std::env::var("TAWKATHON_LOCAL_BIN") {
        let p = PathBuf::from(override_bin.trim());
        if p.is_file() {
            let dir = p
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            return Ok((dir, p));
        }
    }
    if let (Ok(root), Some(tgt)) = (tawkathon_root(), target()) {
        if let Some((dir, installed)) = latest_installed_any(&root, tgt) {
            if let Ok(bin) = verify_binary(&dir, &installed) {
                return Ok((dir, bin));
            }
        }
    }
    if let Some(local) = find_local_dev_binary() {
        return Ok(local);
    }
    Err("Snowdrift is not installed yet — click Install Snowdrift to download.".into())
}

/// Spawn a verified `LaunchSession` (direct into online match) and track the child process.
pub fn launch_verified_session(
    binary: &Path,
    dir: &Path,
    session: &LaunchSession,
) -> Result<(), String> {
    let _op = OPERATION
        .try_lock()
        .map_err(|_| "A Tawkathon operation is already in progress.")?;
    if running_match_id().is_some() {
        return Err("Tawkathon is already running. Switch to its window to keep playing.".into());
    }
    let child = spawn_game(binary, dir, session)?;
    let running = RunningGame {
        child,
        match_id: session.match_id().to_owned(),
    };
    *game_slot()
        .lock()
        .map_err(|_| "Could not track the game process.")? = Some(running);
    Ok(())
}

/// Spawn `tawkathon-native` as a standalone native OS window opening straight into its
/// main client menu (Play, Ranked, Find Match, Leaderboard, Champion Select & all modes).
pub fn launch_standalone_window() -> Result<(), String> {
    let _op = OPERATION
        .try_lock()
        .map_err(|_| "A Tawkathon operation is already in progress.")?;
    if running_match_id().is_some() {
        return Err("Tawkathon is already running. Switch to its window to keep playing.".into());
    }
    let (dir, binary) = resolve_launch_binary()?;
    let child = Command::new(&binary)
        .arg("--menu")
        .current_dir(&dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to start Tawkathon window: {e}"))?;
    *game_slot()
        .lock()
        .map_err(|_| "Could not track the game process.")? = Some(RunningGame {
        child,
        match_id: "standalone".to_owned(),
    });
    Ok(())
}

/// Spawn `tawkathon-native` in direct solo/practice mode for the chosen game key (skipping start menu
/// when built with dev tools, or opening directly into Tawkathon otherwise).
pub fn launch_solo_practice(binary: &Path, dir: &Path, game_key: &str) -> Result<(), String> {
    let _op = OPERATION
        .try_lock()
        .map_err(|_| "A Tawkathon operation is already in progress.")?;
    if running_match_id().is_some() {
        return Err("Tawkathon is already running. Switch to its window to keep playing.".into());
    }
    let mut cmd = Command::new(binary);
    cmd.current_dir(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match game_key {
        "city_heist" => {
            cmd.arg("--solo");
        }
        "board" => {
            cmd.args(["--practice", "board"]);
        }
        k if !k.is_empty() && k != "arcade_bouts" => {
            cmd.args(["--practice", k]);
        }
        _ => {}
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("Could not launch Tawkathon: {e}"))?;
    let running = RunningGame {
        child,
        match_id: format!("solo-{game_key}"),
    };
    *game_slot()
        .lock()
        .map_err(|_| "Could not track the game process.")? = Some(running);
    Ok(())
}

// ── Native Tawkathon Launcher UI (matches apps/tawks/.../native-tawkathon.svelte) ──

#[derive(Clone, Copy, PartialEq, Eq)]
enum BusyPhase {
    Idle,
    Checking,
    Installing,
    Launching,
}

#[derive(Clone)]
struct CachedRelease {
    available_version: String,
    download_url: String,
    sha256: String,
    checked_at: std::time::Instant,
}

static RELEASE_CACHE: OnceLock<Mutex<Option<CachedRelease>>> = OnceLock::new();

fn cached_release() -> Option<CachedRelease> {
    let guard = RELEASE_CACHE.get_or_init(|| Mutex::new(None)).lock().ok()?;
    guard.clone().filter(|c| c.checked_at.elapsed() < Duration::from_secs(300))
}

fn store_release_cache(version: String, url: String, sha256: String) {
    if let Ok(mut guard) = RELEASE_CACHE.get_or_init(|| Mutex::new(None)).lock() {
        *guard = Some(CachedRelease {
            available_version: version,
            download_url: url,
            sha256,
            checked_at: std::time::Instant::now(),
        });
    }
}

fn status_from_cache(root: &Path) -> Option<NativeStatus> {
    let rel = cached_release()?;
    let tgt = target()?;
    let installed = latest_installed_any(root, tgt);
    let active = running_match_id();
    let update_available = installed.as_ref().is_some_and(|(_, cur)| {
        cur.version != rel.available_version || cur.sha256 != rel.sha256
    });
    Some(NativeStatus {
        supported: true,
        installed_version: installed.map(|(_, i)| i.version),
        available_version: Some(rel.available_version),
        download_url: Some(rel.download_url),
        update_available,
        running: active.is_some(),
        running_match_id: active,
        release_error: None,
    })
}

fn ensure_native_tawkathon_styles() {
    if with_ui(|ui| ui.has_rule("ntwk::root")) {
        return;
    }
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "ntwk::root",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        min_h: Some(260.0),
                        pad: Some(Edges::all(24.0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        bg: Some(Color::rgb(11, 14, 21)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::card",
                    base: StylePatch {
                        w: Some(Size::Px(460.0)),
                        pad: Some(Edges::xy(28.0, 32.0)),
                        gap: Some(14.0),
                        align: Some(Align::Center),
                        radius: Some(Corners::all(14.0)),
                        bg: Some(Color::rgb(18, 22, 31)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 22)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::icon_badge",
                    base: StylePatch {
                        w: Some(Size::Px(48.0)),
                        h: Some(Size::Px(48.0)),
                        radius: Some(Corners::all(12.0)),
                        bg: Some(Color::rgba(52, 211, 153, 28)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(52, 211, 153, 80)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::icon",
                    base: StylePatch {
                        w: Some(Size::Px(24.0)),
                        h: Some(Size::Px(24.0)),
                        color: Some(Color::rgb(52, 211, 153)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::title",
                    base: StylePatch {
                        font_size: Some(26.0),
                        font_weight: Some(700),
                        color: Some(Color::rgb(250, 250, 250)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::desc",
                    base: StylePatch {
                        font_size: Some(14.0),
                        color: Some(Color::rgb(161, 161, 170)),
                        wrap: Some(true),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::meta",
                    base: StylePatch {
                        pad: Some(Edges::xy(5.0, 12.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgba(255, 255, 255, 10)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 18)),
                        font_size: Some(12.0),
                        color: Some(Color::rgb(212, 212, 216)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::actions",
                    base: StylePatch {
                        gap: Some(10.0),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        wrap: Some(true),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::btn",
                    base: StylePatch {
                        h: Some(Size::Px(38.0)),
                        pad: Some(Edges::xy(0.0, 18.0)),
                        radius: Some(Corners::all(9.0)),
                        bg: Some(Color::rgb(30, 36, 48)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 28)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        font_size: Some(14.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(244, 244, 245)),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(42, 50, 66)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![
                        VariantBlock {
                            name: "primary",
                            patch: StylePatch {
                                bg: Some(Color::rgb(52, 211, 153)),
                                border_color: Some(Color::rgb(52, 211, 153)),
                                color: Some(Color::rgb(9, 13, 22)),
                                ..Default::default()
                            },
                        },
                        VariantBlock {
                            name: "disabled",
                            patch: StylePatch {
                                bg: Some(Color::rgb(39, 44, 56)),
                                border_color: Some(Color::rgba(255, 255, 255, 16)),
                                color: Some(Color::rgb(148, 163, 184)),
                                ..Default::default()
                            },
                        },
                        VariantBlock {
                            name: "danger",
                            patch: StylePatch {
                                bg: Some(Color::rgba(239, 68, 68, 36)),
                                border_color: Some(Color::rgba(239, 68, 68, 120)),
                                color: Some(Color::rgb(252, 165, 165)),
                                ..Default::default()
                            },
                        },
                    ],
                },
                StyleRule {
                    class: "ntwk::prog_box",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::all(12.0)),
                        gap: Some(7.0),
                        radius: Some(Corners::all(10.0)),
                        bg: Some(Color::rgb(12, 16, 24)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(52, 211, 153, 64)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "hidden",
                        patch: StylePatch {
                            h: Some(Size::Px(0.0)),
                            pad: Some(Edges::all(0.0)),
                            border_width: Some(0.0),
                            overflow: Some(Overflow::Clip),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "ntwk::prog_row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        align: Some(Align::Center),
                        justify: Some(Justify::Between),
                        gap: Some(8.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::prog_phase",
                    base: StylePatch {
                        font_size: Some(12.5),
                        font_weight: Some(700),
                        color: Some(Color::rgb(244, 244, 245)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::prog_pct",
                    base: StylePatch {
                        font_size: Some(12.5),
                        font_weight: Some(800),
                        color: Some(Color::rgb(52, 211, 153)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::prog_track",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(10.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgb(30, 36, 48)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::prog_fill",
                    base: StylePatch {
                        w: Some(Size::Pct(0.0)),
                        h: Some(Size::Fill),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgb(52, 211, 153)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::prog_detail",
                    base: StylePatch {
                        font_size: Some(11.5),
                        color: Some(Color::rgb(148, 163, 184)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "ntwk::notice",
                    base: StylePatch {
                        font_size: Some(12.5),
                        color: Some(Color::rgb(134, 239, 172)),
                        wrap: Some(true),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "error",
                        patch: StylePatch {
                            color: Some(Color::rgb(248, 113, 113)),
                            ..Default::default()
                        },
                    }],
                },
            ],
        });
    });
}

fn native_game_title_and_desc(wf: &WorkflowResource) -> (String, &'static str) {
    if let Some(slug) = wf
        .workflow_id
        .strip_prefix("wf-classic-")
        .and_then(|s| s.strip_suffix("-bot"))
    {
        let pretty = match slug {
            "ghosts" => "Ghost Busting",
            "tank" => "Tank Clash",
            "crumble" => "Crumble Run",
            "balloon" => "Balloon Brawl",
            "hotpotato" => "Hot Potato Panic",
            "bumper" => "Bumper Balls",
            "dodgeball" => "Dodgeball",
            "race" => "Rocker Rally",
            "shooter" => "Paint Blasters",
            "coins" => "Coin Scramble",
            "tug" => "Tug of War",
            "soccer" => "Soccer",
            "hockey" => "Hockey",
            "basketball" => "Basketball",
            "football" => "Football",
            "volleyball" => "Volleyball",
            "tennis" => "Tennis",
            "jetski" => "Jet Ski",
            "kart" => "Kart Race",
            "powder" => "Powder Run",
            "flux_skip" => "Flux Skip",
            "rime" => "Rime Slide",
            "fuse" => "Fuse",
            "lastfloor" => "Last Floor",
            "teeter" => "Teeter",
            "glass" => "Glass Bridge",
            "echo" => "Echo",
            "lineup" => "Lineup",
            "stencil" => "Stencil",
            "mugshot" => "Mugshot",
            "blueprints" => "Blueprints",
            "diner" => "Diner Dash",
            "bridgecrew" => "Bridge Crew",
            "gallery" => "Ghost Gallery",
            "retake" => "Site Retake",
            "sumo" => "Sumo",
            other => other,
        };
        return (
            pretty.to_string(),
            "Native Bevy 3D minigame · Opens in its own high-FPS game window.",
        );
    }
    (
        "Tawkathon".to_string(),
        "A board game with a bout after every round. It opens in its own game window.",
    )
}

/// Mount the web-parity Tawkathon / native Bevy minigame desktop installer / updater / launcher card.
pub fn mount_native_tawkathon(parent: NodeId, wf: &WorkflowResource) {
    ensure_native_tawkathon_styles();

    let (game_title, idle_desc) = native_game_title_and_desc(wf);
    let wf_owned = Arc::new(wf.clone());
    let match_id = wf
        .inputs
        .get("party")
        .and_then(|v| v.get("match_id"))
        .and_then(|v| v.as_str())
        .map(String::from);

    // Synchronous local install + cached release check so the card renders immediately without flicker.
    let cached_hit = tawkathon_root()
        .ok()
        .and_then(|root| status_from_cache(&root));
    let has_cache = cached_hit.is_some();
    let initial_status = cached_hit.unwrap_or_else(|| {
        tawkathon_root()
            .map(|root| check_status(&root, false))
            .unwrap_or_else(|e| NativeStatus {
                release_error: Some(e),
                ..Default::default()
            })
    });

    let status_sig = create_signal(initial_status);
    let initial_prog = active_install_progress();
    let busy_sig = create_signal(if initial_prog.is_some() {
        BusyPhase::Installing
    } else if has_cache {
        BusyPhase::Idle
    } else {
        BusyPhase::Checking
    });
    let progress_sig = create_signal::<Option<InstallProgress>>(initial_prog);
    let message_sig = create_signal::<Option<(String, bool)>>(None);

    let root = el_col();
    let card = el_col();
    let icon_badge = el_col();
    let icon = el_icon("gamepad-2");
    let title = el_text(game_title.clone());
    let desc = el_text(idle_desc);
    let meta = el_text("Checking installation…");
    let prog_box = el_col();
    let prog_hdr = el_row();
    let prog_phase = el_text("");
    let prog_pct = el_text("");
    let prog_track = el_row();
    let prog_fill = el_row();
    let prog_foot = el_row();
    let prog_left = el_text("");
    let prog_right = el_text("");
    let actions_row = el_row();
    let notice = el_text("");

    with_ui(|ui| {
        ui.add_class(root, "ntwk::root");
        ui.add_class(card, "ntwk::card");
        ui.add_class(icon_badge, "ntwk::icon_badge");
        ui.add_class(icon, "ntwk::icon");
        ui.add_class(title, "ntwk::title");
        ui.add_class(desc, "ntwk::desc");
        ui.add_class(meta, "ntwk::meta");
        ui.add_class(prog_box, "ntwk::prog_box");
        ui.set_variant(prog_box, "hidden", true);
        ui.add_class(prog_hdr, "ntwk::prog_row");
        ui.add_class(prog_phase, "ntwk::prog_phase");
        ui.add_class(prog_pct, "ntwk::prog_pct");
        ui.add_class(prog_track, "ntwk::prog_track");
        ui.add_class(prog_fill, "ntwk::prog_fill");
        ui.add_class(prog_foot, "ntwk::prog_row");
        ui.add_class(prog_left, "ntwk::prog_detail");
        ui.add_class(prog_right, "ntwk::prog_detail");
        ui.add_class(actions_row, "ntwk::actions");
        ui.add_class(notice, "ntwk::notice");

        ui.append_child(icon_badge, icon);
        ui.append_child(card, icon_badge);
        ui.append_child(card, title);
        ui.append_child(card, desc);
        ui.append_child(card, meta);
        ui.append_child(prog_hdr, prog_phase);
        ui.append_child(prog_hdr, prog_pct);
        ui.append_child(prog_track, prog_fill);
        ui.append_child(prog_foot, prog_left);
        ui.append_child(prog_foot, prog_right);
        ui.append_child(prog_box, prog_hdr);
        ui.append_child(prog_box, prog_track);
        ui.append_child(prog_box, prog_foot);
        ui.append_child(card, prog_box);
        ui.append_child(card, actions_row);
        ui.append_child(card, notice);
        ui.append_child(root, card);
        ui.append_child(parent, root);
    });

    // Dedicated lightweight effect for smooth 15Hz progress bar updates without rebuilding buttons.
    create_effect(move || {
        let prog = progress_sig.get();
        with_ui(|ui| match prog {
            Some(p) => {
                let pct = p.percent();
                ui.set_variant(prog_box, "hidden", false);
                ui.set_text(prog_phase, p.phase_label());
                ui.set_text(prog_pct, format!("{:.0}%", pct));
                ui.set_w_pct(prog_fill, pct);
                ui.set_text(prog_left, p.detail_left());
                ui.set_text(prog_right, p.detail_right());
            }
            None => {
                ui.set_variant(prog_box, "hidden", true);
                ui.set_w_pct(prog_fill, 0.0);
            }
        });
    });

    // Background release check + 2s running-process poll (cleaned up on unmount).
    let alive = Arc::new(AtomicBool::new(true));
    let alive_clean = alive.clone();
    on_cleanup(move || alive_clean.store(false, Ordering::Relaxed));

    let alive_bg = alive.clone();
    spawn_bg(move || {
        if let Ok(root_dir) = tawkathon_root() {
            if !has_cache {
                let fresh = check_status(&root_dir, true);
                post_ui_task(move || {
                    status_sig.set(fresh);
                    busy_sig.set(BusyPhase::Idle);
                });
            }
            while alive_bg.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_secs(2));
                if !alive_bg.load(Ordering::Relaxed) {
                    break;
                }
                let local = check_status(&root_dir, false);
                post_ui_task(move || {
                    let Some(cur) = status_sig.try_get() else {
                        return;
                    };
                    let next_update = match (&local.installed_version, &cur.available_version) {
                        (Some(inst), Some(avail)) => inst != avail,
                        _ => false,
                    };
                    if cur.installed_version != local.installed_version
                        || cur.running != local.running
                        || cur.running_match_id != local.running_match_id
                        || cur.update_available != next_update
                    {
                        status_sig.update(|s| {
                            s.installed_version = local.installed_version;
                            s.running = local.running;
                            s.running_match_id = local.running_match_id;
                            s.update_available = next_update;
                        });
                    }
                });
            }
        } else {
            post_ui_task(move || busy_sig.set(BusyPhase::Idle));
        }
    });

    let wf_for_ui = wf_owned.clone();
    create_effect(move || {
        let st = status_sig.get();
        let busy = busy_sig.get();
        let msg = message_sig.get();
        let installed = st.installed_version.is_some();
        let playing_here = st.running
            && match_id
                .as_deref()
                .is_some_and(|m| st.running_match_id.as_deref() == Some(m));

        let desc_text = if playing_here {
            "Your lobby is open in the game window. Close the game to return here."
        } else {
            idle_desc
        };

        let meta_text = match (
            st.installed_version.as_deref(),
            st.available_version.as_deref(),
            st.update_available,
        ) {
            (Some(inst), Some(avail), true) => {
                format!("Installed v{inst}  ·  Update v{avail} available")
            }
            (Some(inst), _, _) => format!("Installed v{inst}  ·  Ready to launch"),
            (None, Some(avail), _) => format!("Not installed  ·  Latest v{avail}"),
            (None, None, _) if busy == BusyPhase::Checking => "Checking for releases…".into(),
            (None, None, _) => "Not installed".into(),
        };

        let open_lbl = format!("Play {game_title}");
        let running_lbl = format!("{game_title} is running");
        let primary_label: String = match busy {
            BusyPhase::Checking => "Checking for updates…".into(),
            BusyPhase::Installing => {
                if installed {
                    "Updating Tawkathon…".into()
                } else {
                    "Installing Tawkathon…".into()
                }
            }
            BusyPhase::Launching => format!("Opening {game_title}…"),
            BusyPhase::Idle => {
                if st.running {
                    running_lbl
                } else if !installed {
                    "Install Tawkathon".into()
                } else if st.update_available {
                    "Update Tawkathon".into()
                } else if game_title == "Tawkathon" {
                    "Open Tawkathon".into()
                } else {
                    open_lbl
                }
            }
        };

        let disabled = busy != BusyPhase::Idle || st.running || !st.supported;
        let wf_btn = wf_for_ui.clone();
        let do_install = !installed || st.update_available;
        let was_installed = installed;
        let alive_for_dl = alive.clone();
        let alive_for_chk = alive.clone();

        with_ui(|ui| {
            ui.set_text(desc, desc_text.to_string());
            ui.set_text(meta, meta_text);
            ui.clear_children(actions_row);

            // Primary action button: Install / Update / Open Tawkathon
            let primary = ui.mk_button(primary_label);
            ui.add_class(primary, "ntwk::btn");
            if disabled {
                ui.set_variant(primary, "disabled", true);
            } else {
                ui.set_variant(primary, "primary", true);
                ui.set_on_press(primary, move || {
                    if do_install {
                        busy_sig.set(BusyPhase::Installing);
                        progress_sig.set(Some(InstallProgress::fetching()));
                        message_sig.set(None);
                        let cancel = Arc::new(AtomicBool::new(false));
                        let alive_prog = alive_for_dl.clone();
                        let alive_done = alive_for_dl.clone();
                        spawn_bg(move || {
                            let res = install_latest_with_progress(cancel, move |p| {
                                if alive_prog.load(Ordering::Relaxed) {
                                    post_ui_task(move || {
                                        if progress_sig.try_get().is_some() {
                                            progress_sig.set(Some(p));
                                        }
                                    });
                                }
                            });
                            match res {
                                Ok(next) => {
                                    let ok_msg = if was_installed {
                                        "Tawkathon updated & SHA-256 verified. Press Open Tawkathon to join."
                                    } else {
                                        "Tawkathon installed & SHA-256 verified. Press Open Tawkathon to join."
                                    };
                                    post_ui_task(move || {
                                        if !alive_done.load(Ordering::Relaxed) {
                                            return;
                                        }
                                        status_sig.set(next);
                                        busy_sig.set(BusyPhase::Idle);
                                        progress_sig.set(None);
                                        message_sig.set(Some((ok_msg.into(), false)));
                                    });
                                }
                                Err(err) => {
                                    post_ui_task(move || {
                                        if !alive_done.load(Ordering::Relaxed) {
                                            return;
                                        }
                                        busy_sig.set(BusyPhase::Idle);
                                        progress_sig.set(None);
                                        message_sig.set(Some((err, true)));
                                    });
                                }
                            }
                        });
                    } else {
                        busy_sig.set(BusyPhase::Launching);
                        message_sig.set(Some(("Joining lobby & starting Tawkathon…".into(), false)));
                        let wf_launch = wf_btn.clone();
                        spawn_bg(move || match launch_for_workflow(&wf_launch) {
                            Ok(next) => {
                                post_ui_task(move || {
                                    status_sig.set(next);
                                    busy_sig.set(BusyPhase::Idle);
                                    message_sig.set(None);
                                });
                            }
                            Err(err) => {
                                post_ui_task(move || {
                                    busy_sig.set(BusyPhase::Idle);
                                    message_sig.set(Some((err, true)));
                                });
                            }
                        });
                    }
                });
            }
            ui.append_child(actions_row, primary);

            // Cancel button while an in-app download / update is in progress
            if busy == BusyPhase::Installing {
                let cancel_btn = ui.mk_button("Cancel");
                ui.add_class(cancel_btn, "ntwk::btn");
                ui.set_variant(cancel_btn, "danger", true);
                ui.set_on_press(cancel_btn, move || {
                    cancel_active_install();
                    message_sig.set(Some(("Cancelling download…".into(), false)));
                });
                ui.append_child(actions_row, cancel_btn);
            }

            // If installed with an update available, also offer direct launch of current version
            if installed && st.update_available && !st.running && busy == BusyPhase::Idle {
                let launch_cur = ui.mk_button("Launch current");
                ui.add_class(launch_cur, "ntwk::btn");
                let wf_launch = wf_for_ui.clone();
                ui.set_on_press(launch_cur, move || {
                    busy_sig.set(BusyPhase::Launching);
                    message_sig.set(Some(("Joining lobby & starting Tawkathon…".into(), false)));
                    let wf_go = wf_launch.clone();
                    spawn_bg(move || match launch_for_workflow(&wf_go) {
                        Ok(next) => {
                            post_ui_task(move || {
                                status_sig.set(next);
                                busy_sig.set(BusyPhase::Idle);
                                message_sig.set(None);
                            });
                        }
                        Err(err) => {
                            post_ui_task(move || {
                                busy_sig.set(BusyPhase::Idle);
                                message_sig.set(Some((err, true)));
                            });
                        }
                    });
                });
                ui.append_child(actions_row, launch_cur);
            }

            // In-app Check Updates button (replaces external browser "Download link")
            if busy == BusyPhase::Idle && !st.running {
                let chk_btn = ui.mk_button("Check Updates");
                ui.add_class(chk_btn, "ntwk::btn");
                ui.set_on_press(chk_btn, move || {
                    busy_sig.set(BusyPhase::Checking);
                    message_sig.set(None);
                    let alive_bg = alive_for_chk.clone();
                    spawn_bg(move || {
                        let fresh = tawkathon_root()
                            .map(|r| check_status(&r, true))
                            .unwrap_or_default();
                        post_ui_task(move || {
                            if !alive_bg.load(Ordering::Relaxed) {
                                return;
                            }
                            busy_sig.set(BusyPhase::Idle);
                            let note = if fresh.update_available {
                                Some((
                                    format!(
                                        "Update v{} ready to download in-app.",
                                        fresh.available_version.as_deref().unwrap_or("new")
                                    ),
                                    false,
                                ))
                            } else if let Some(err) = fresh.release_error.clone() {
                                Some((err, true))
                            } else if fresh.installed_version.is_some() {
                                Some(("Tawkathon is up to date.".into(), false))
                            } else {
                                None
                            };
                            status_sig.set(fresh);
                            message_sig.set(note);
                        });
                    });
                });
                ui.append_child(actions_row, chk_btn);
            }

            // Status / error line
            if let Some((text, is_err)) = msg {
                ui.set_text(notice, text);
                ui.set_variant(notice, "error", is_err);
            } else if let Some(err) = st.release_error {
                ui.set_text(notice, err);
                ui.set_variant(notice, "error", true);
            } else {
                ui.set_text(notice, String::new());
                ui.set_variant(notice, "error", false);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "forma-tawkathon-test-{}-{}",
                std::process::id(),
                timestamp()
            ));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn fixture(root: &Path, version: &str, entries: &[(&str, &[u8])]) -> (PathBuf, Manifest) {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            zip.start_file(*name, zip::write::FileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let archive = root.join(format!("{version}.zip"));
        fs::write(&archive, bytes).unwrap();
        let tgt = target().unwrap();
        let manifest = Manifest {
            schema_version: 1,
            version: version.into(),
            platforms: BTreeMap::from([(
                tgt.into(),
                Artifact {
                    url: format!("https://cdn.tawks.app/downloads/tawkathon/{version}/{tgt}.zip"),
                    sha256: digest(&archive).unwrap(),
                    executable: executable(tgt).into(),
                },
            )]),
        };
        (archive, manifest)
    }

    #[test]
    fn rejects_untrusted_manifest_urls_and_archive_escapes() {
        let t = Temp::new();
        let (_, mut manifest) = fixture(&t.0, "1.2.3", &[]);
        let tgt = target().unwrap();
        assert!(artifact(&manifest, tgt).is_ok());
        manifest
            .platforms
            .get_mut(tgt)
            .unwrap()
            .url
            .push_str("?redirect=evil");
        assert!(artifact(&manifest, tgt).is_err());
        manifest.version = "../../escape".into();
        assert!(artifact(&manifest, tgt).is_err());

        for name in ["../evil", "/absolute", "a/../../evil", "a\\evil", "a:stream", ""] {
            assert!(safe_archive_path(name).is_err(), "accepted {name}");
        }
        assert!(safe_archive_path("assets/models/player.glb").is_ok());
    }

    #[test]
    fn installs_verifies_checksum_and_detects_tampering() {
        let t = Temp::new();
        let tgt = target().unwrap();
        let bin = executable(tgt);
        let (archive, manifest) = fixture(&t.0, "1.0.0", &[(bin, b"game-v1")]);
        let installed =
            install_archive(&t.0, &archive, &t.0.join("stage1"), &manifest, tgt).unwrap();
        let (dir, found) = latest_installed(&t.0, tgt).unwrap();
        assert_eq!(found.version, "1.0.0");
        assert!(verify_binary(&dir, &installed).is_ok());

        fs::write(dir.join(bin), b"tampered").unwrap();
        assert!(verify_binary(&dir, &installed).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn credentials_travel_over_stdin_only() {
        use std::os::unix::fs::PermissionsExt;
        let t = Temp::new();
        let prog = t.0.join("game");
        fs::write(
            &prog,
            b"#!/bin/sh\nprintf '%s\\n' \"$@\" > arguments\ncat > input\n",
        )
        .unwrap();
        fs::set_permissions(&prog, fs::Permissions::from_mode(0o755)).unwrap();
        let session = LaunchSession {
            protocol: 1,
            pass: PartyPass {
                token: "native-secret".into(),
                ws_url: "wss://rspc.tawks.app/party/ws".into(),
                match_id: "room-1".into(),
            },
            instance_id: "inst-1".into(),
            workflow_id: "wf-party-bot".into(),
            user_id: "USR-1".into(),
            lobby_id: Some("LBY-1".into()),
            models: vec![],
            direct_launch: false,
            chosen_build: vec![],
        };
        let mut child = spawn_game(&prog, &t.0, &session).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(
            fs::read_to_string(t.0.join("arguments")).unwrap(),
            "--tawks-stdin\n"
        );
        let input: Value = serde_json::from_slice(&fs::read(t.0.join("input")).unwrap()).unwrap();
        assert_eq!(input["pass"]["token"], "native-secret");
    }

    #[test]
    fn install_progress_reports_phases_percentages_and_cancellation() {
        let dl = InstallProgress {
            phase: InstallPhase::Downloading,
            version: Some("0.2.0".into()),
            bytes_done: 50 * 1024 * 1024,
            bytes_total: Some(100 * 1024 * 1024),
            bytes_per_sec: 10.0 * 1024.0 * 1024.0,
            files_done: 0,
            files_total: 0,
        };
        assert!((dl.percent() - 43.5).abs() < 0.1);
        assert_eq!(dl.detail_left(), "50.0 MB / 100.0 MB");
        assert!(dl.detail_right().contains("10.0 MB/s"));
        assert!(dl.detail_right().contains("~5s left"));

        // Verify extraction & finalizing progress callbacks emit in order
        let t = Temp::new();
        let tgt = target().unwrap();
        let bin = executable(tgt);
        let (archive, manifest) = fixture(
            &t.0,
            "1.1.0",
            &[(bin, b"game-v2"), ("assets/readme.txt", b"hello")],
        );
        let cancel = AtomicBool::new(false);
        let mut phases = Vec::new();
        let mut on_prog = |p: InstallProgress| phases.push(p.phase);
        install_archive_with_progress(
            &t.0,
            &archive,
            None,
            &t.0.join("stage_ok"),
            &manifest,
            tgt,
            &cancel,
            &mut on_prog,
        )
        .unwrap();
        assert!(phases.contains(&InstallPhase::Extracting));
        assert!(phases.contains(&InstallPhase::Finalizing));
        assert_eq!(phases.last(), Some(&InstallPhase::Done));

        // Verify cancellation immediately aborts extraction cleanly
        let cancel_now = AtomicBool::new(true);
        let mut noop = |_| {};
        let err = install_archive_with_progress(
            &t.0,
            &archive,
            None,
            &t.0.join("stage_cancel"),
            &manifest,
            tgt,
            &cancel_now,
            &mut noop,
        )
        .unwrap_err();
        assert!(err.contains("cancelled"), "expected cancellation error, got {err}");
    }
}
