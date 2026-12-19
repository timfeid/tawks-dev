//! Local ROM & pinned `libretro` Core Cache Manager (`~/.tawks/emu/`) with SHA-256 verification
//! and gated HTTP download support so P1 & P2 always boot bit-identical cores and ROMs.

use crate::builtin_core::{BUILTIN_CORE_ID, BUILTIN_CORE_SHA256, BUILTIN_ROM_SHA256};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConsolePlatform {
    Builtin,
    Nes,
    Snes,
    GameBoy,
    Gba,
    Genesis,
    Ps1,
    N64,
    GameCube,
    Arcade,
}

impl ConsolePlatform {
    pub fn label(self) -> &'static str {
        match self {
            Self::Builtin => "Built-In",
            Self::Nes => "NES",
            Self::Snes => "SNES",
            Self::GameBoy => "Game Boy",
            Self::Gba => "GBA",
            Self::Genesis => "Genesis",
            Self::Ps1 => "PS1",
            Self::N64 => "N64",
            Self::GameCube => "GameCube",
            Self::Arcade => "Arcade",
        }
    }

    pub fn recommended_core_prefix(self) -> &'static str {
        match self {
            Self::Builtin => BUILTIN_CORE_ID,
            Self::Nes => "fceumm",
            Self::Snes => "snes9x",
            Self::GameBoy => "gambatte",
            Self::Gba => "mgba",
            Self::Genesis => "genesis_plus_gx",
            Self::Ps1 => "pcsx_rearmed",
            Self::N64 => "mupen64plus_next",
            Self::GameCube => "dolphin",
            Self::Arcade => "fbneo",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "nes" => Some(Self::Nes),
            "sfc" | "smc" => Some(Self::Snes),
            "gb" | "gbc" => Some(Self::GameBoy),
            "gba" => Some(Self::Gba),
            "md" | "gen" | "smd" => Some(Self::Genesis),
            "cue" | "chd" | "pbp" | "bin" => Some(Self::Ps1),
            "z64" | "n64" | "v64" => Some(Self::N64),
            "gcm" | "rvz" | "gcz" | "ciso" | "iso" => Some(Self::GameCube),
            "zip" => Some(Self::Arcade),
            _ => None,
        }
    }

    pub fn from_dir_hint(dir_name: &str) -> Option<Self> {
        match dir_name.to_ascii_lowercase().as_str() {
            "nes" | "famicom" => Some(Self::Nes),
            "snes" | "sfc" | "super-nintendo" => Some(Self::Snes),
            "gb" | "gbc" | "gameboy" => Some(Self::GameBoy),
            "gba" => Some(Self::Gba),
            "genesis" | "megadrive" | "md" => Some(Self::Genesis),
            "ps1" | "psx" | "playstation" => Some(Self::Ps1),
            "n64" | "nintendo64" => Some(Self::N64),
            "gamecube" | "gc" | "ngc" => Some(Self::GameCube),
            "arcade" | "mame" | "fbneo" => Some(Self::Arcade),
            _ => None,
        }
    }

    /// Detects the true console platform for a ROM file on disk.
    /// For `.zip` archives, inspects the archive's entry table (zero decompression) to classify
    /// zipped SNES (`.sfc`/`.smc`), N64 (`.z64`/`.n64`/`.v64`), NES, GB/GBA, Genesis, PS1, etc.
    /// accurately instead of labeling every `.zip` as Arcade (`fbneo`).
    pub fn detect_for_path(path: &Path) -> Option<Self> {
        let ext = path.extension().and_then(|e| e.to_str())?;
        if !ext.eq_ignore_ascii_case("zip") {
            return Self::from_extension(ext);
        }
        if let Ok(file) = std::fs::File::open(path) {
            if let Ok(mut archive) = zip::ZipArchive::new(file) {
                for i in 0..archive.len() {
                    if let Ok(entry) = archive.by_index_raw(i) {
                        let name = entry.name();
                        if let Some(inner_ext) = Path::new(name).extension().and_then(|e| e.to_str())
                        {
                            if !inner_ext.eq_ignore_ascii_case("zip") {
                                if let Some(plat) = Self::from_extension(inner_ext) {
                                    return Some(plat);
                                }
                            }
                        }
                    }
                }
            }
        }
        for anc in path.ancestors().skip(1).take(3) {
            if let Some(name) = anc.file_name().and_then(|s| s.to_str()) {
                if let Some(plat) = Self::from_dir_hint(name) {
                    return Some(plat);
                }
            }
        }
        Some(Self::Arcade)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalRomEntry {
    pub id: String,
    pub title: String,
    pub platform: ConsolePlatform,
    pub rom_path: Option<PathBuf>,
    pub core_path: Option<PathBuf>,
    pub rom_sha256: String,
    pub core_sha256: String,
    pub size_bytes: u64,
    pub ready_to_play: bool,
}

pub fn default_emu_root() -> PathBuf {
    if let Ok(custom) = std::env::var("TAWKS_EMU_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".tawks").join("emu")
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let digest = h.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let digest = h.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn core_library_ext() -> &'static str {
    if cfg!(target_os = "macos") {
        "dylib"
    } else if cfg!(target_os = "windows") {
        "dll"
    } else {
        "so"
    }
}

pub fn current_os_tag() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

/// Entry returned by the games server's `GET /party/emu/roms` endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteRomItem {
    pub id: String,
    pub title: String,
    pub platform: String,
    pub platform_label: String,
    pub recommended_core: String,
    pub filename: String,
    pub rel_path: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub sha256: Option<String>,
    pub download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteCoreItem {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub platform_os: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub sha256: Option<String>,
    pub download_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RemoteCatalog {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub has_library: bool,
    #[serde(default)]
    pub roms: Vec<RemoteRomItem>,
    #[serde(default)]
    pub cores: Vec<RemoteCoreItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteOnlineRoom {
    pub id: String,
    pub host_user_id: String,
    pub host_name: String,
    #[serde(default)]
    pub rom_id: Option<String>,
    pub rom_title: String,
    pub rom_sha256: String,
    pub core_id: String,
    pub core_sha256: String,
    pub host_addr: String,
    #[serde(default)]
    pub webrtc_signaling: bool,
    #[serde(default)]
    pub has_shared_rom: bool,
    #[serde(default)]
    pub rom_filename: Option<String>,
    pub current_frame: u64,
    pub input_delay: u32,
    #[serde(default)]
    pub updated_at_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudStateSlot {
    pub slot: u8,
    pub label: String,
    pub saved_by: String,
    pub size_bytes: u64,
    pub updated_at_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteReplayEntry {
    pub id: String,
    pub title: String,
    pub rom_title: String,
    pub rom_sha256: String,
    pub core_id: String,
    pub recorded_by: String,
    pub total_frames: u64,
    pub duration_secs: f32,
    pub size_bytes: u64,
    pub created_at_unix: i64,
    pub download_url: String,
}

pub struct EmuLibrary {
    pub root: PathBuf,
    pub cores_dir: PathBuf,
    pub roms_dir: PathBuf,
    pub shared_roms_dir: PathBuf,
    pub saves_dir: PathBuf,
    pub replays_dir: PathBuf,
}

impl Default for EmuLibrary {
    fn default() -> Self {
        Self::new(default_emu_root())
    }
}

impl EmuLibrary {
    pub fn new(root: PathBuf) -> Self {
        let cores_dir = root.join("cores");
        let roms_dir = root.join("roms");
        let shared_roms_dir = root.join("shared_roms");
        let saves_dir = root.join("saves");
        let replays_dir = root.join("replays");
        let _ = std::fs::create_dir_all(&cores_dir);
        let _ = std::fs::create_dir_all(&roms_dir);
        let _ = std::fs::create_dir_all(&shared_roms_dir);
        let _ = std::fs::create_dir_all(&saves_dir);
        let _ = std::fs::create_dir_all(&replays_dir);
        Self {
            root,
            cores_dir,
            roms_dir,
            shared_roms_dir,
            saves_dir,
            replays_dir,
        }
    }

    /// Scans local `~/.tawks/emu/{cores,roms}` and returns all playable titles (always including
    /// the built-in 2-player deterministic test core so local & online rollback work immediately).
    pub fn scan(&self) -> Vec<LocalRomEntry> {
        let mut entries = vec![LocalRomEntry {
            id: "builtin-hyperpuck-94".into(),
            title: "Hyper Puck '94 (Built-In 2P)".into(),
            platform: ConsolePlatform::Builtin,
            rom_path: None,
            core_path: None,
            rom_sha256: BUILTIN_ROM_SHA256.into(),
            core_sha256: BUILTIN_CORE_SHA256.into(),
            size_bytes: 0,
            ready_to_play: true,
        }];

        // Index installed libretro cores in `cores/` (plus optional `TAWKS_EMU_CORES_DIR`)
        let core_ext = core_library_ext();
        let mut cores: Vec<(String, PathBuf)> = Vec::new();
        let mut core_dirs = vec![self.cores_dir.clone()];
        if let Ok(extra_cores) = std::env::var("TAWKS_EMU_CORES_DIR") {
            let p = PathBuf::from(extra_cores.trim());
            if p.is_dir() {
                core_dirs.push(p);
            }
        }
        for dir in core_dirs {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.extension().and_then(|e| e.to_str()) == Some(core_ext) {
                        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                            cores.push((stem.to_ascii_lowercase(), p));
                        }
                    }
                }
            }
        }

        // Index ROM files in `roms/` (plus optional `TAWKS_EMU_ROMS_DIR`)
        let mut rom_dirs = vec![self.roms_dir.clone()];
        if let Ok(extra) = std::env::var("TAWKS_EMU_ROMS_DIR") {
            let p = PathBuf::from(extra.trim());
            if p.is_dir() {
                rom_dirs.push(p);
            }
        }
        for rom_root in rom_dirs {
            let mut stack = vec![rom_root];
            while let Some(dir) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&dir) else {
                    continue;
                };
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.is_dir() {
                        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                        if name != "cores" && !name.starts_with('.') {
                            stack.push(p);
                        }
                        continue;
                    }
                    if !p.is_file() {
                        continue;
                    }
                    let Some(platform) = ConsolePlatform::detect_for_path(&p) else {
                        continue;
                    };
                    let title = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Unknown ROM")
                        .to_string();
                    let size_bytes = ent.metadata().map(|m| m.len()).unwrap_or(0);
                    let rom_sha256 = if size_bytes <= 64 * 1024 * 1024 {
                        sha256_file(&p).unwrap_or_default()
                    } else {
                        sha256_bytes(format!("{}:{size_bytes}", p.display()).as_bytes())
                    };
                    let prefix = platform.recommended_core_prefix();
                    let core_path = cores
                        .iter()
                        .find(|(name, _)| name.contains(prefix))
                        .map(|(_, cp)| cp.clone());
                    let core_sha256 = core_path
                        .as_deref()
                        .and_then(|cp| sha256_file(cp).ok())
                        .unwrap_or_default();
                    let ready = core_path.is_some();
                    entries.push(LocalRomEntry {
                        id: format!("{}-{}", platform.recommended_core_prefix(), &rom_sha256[..rom_sha256.len().min(12)]),
                        title,
                        platform,
                        rom_path: Some(p),
                        core_path,
                        rom_sha256,
                        core_sha256,
                        size_bytes,
                        ready_to_play: ready,
                    });
                }
            }
        }
        entries
    }

    /// Downloads a ROM or core binary to `dest_dir/filename` and verifies its expected SHA-256 hash
    /// (when `expected_sha256` is non-empty) so joining players always run bit-identical files.
    pub fn download_verified(
        &self,
        url: &str,
        dest_dir: &Path,
        filename: &str,
        expected_sha256: Option<&str>,
    ) -> Result<(PathBuf, String), String> {
        self.download_verified_with_auth(url, None, dest_dir, filename, expected_sha256)
    }

    /// Authenticated download helper used with the games server (`/party/emu/roms/:id` & `/cores/:id`).
    /// Also verifies the server's `X-Rom-Sha256` header automatically if `expected_sha256` is `None`.
    pub fn download_verified_with_auth(
        &self,
        url: &str,
        bearer_token: Option<&str>,
        dest_dir: &Path,
        filename: &str,
        expected_sha256: Option<&str>,
    ) -> Result<(PathBuf, String), String> {
        let _ = std::fs::create_dir_all(dest_dir);
        let safe_name = Path::new(filename)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("rom.bin");
        let target = dest_dir.join(safe_name);

        // Cache hit fast path
        if target.exists() {
            if let Ok(existing_hash) = sha256_file(&target) {
                match expected_sha256 {
                    Some(want) if !want.is_empty() => {
                        if want.eq_ignore_ascii_case(&existing_hash) {
                            return Ok((target, existing_hash));
                        }
                    }
                    _ => return Ok((target, existing_hash)),
                }
            }
        }

        let mut req = ureq::get(url);
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req
            .call()
            .map_err(|e| format!("download failed ({url}): {e}"))?;
        let header_sha = resp
            .header("x-rom-sha256")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let mut bytes = Vec::new();
        resp.into_reader()
            .read_to_end(&mut bytes)
            .map_err(|e| format!("read download body: {e}"))?;

        let actual = sha256_bytes(&bytes);
        let check_hash = expected_sha256
            .filter(|s| !s.is_empty())
            .or(header_sha.as_deref());
        if let Some(want) = check_hash {
            if !want.eq_ignore_ascii_case(&actual) {
                return Err(format!(
                    "SHA-256 mismatch for {safe_name}: expected {want}, got {actual}"
                ));
            }
        }

        static PART_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let seq = PART_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = dest_dir.join(format!("{safe_name}.{}.{seq}.part", std::process::id()));
        std::fs::write(&tmp, &bytes).map_err(|e| format!("write temp file: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("commit download: {e}"));
        }
        Ok((target, actual))
    }

    /// Finds an installed local `libretro` core matching `core_prefix` (e.g. `"snes9x"`, `"mgba"`).
    pub fn find_installed_core(&self, core_prefix: &str) -> Option<PathBuf> {
        let ext = core_library_ext();
        let needle = core_prefix.to_ascii_lowercase();
        let rd = std::fs::read_dir(&self.cores_dir).ok()?;
        for ent in rd.flatten() {
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) == Some(ext) {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    if stem.to_ascii_lowercase().contains(&needle) {
                        return Some(p);
                    }
                }
            }
        }
        None
    }

    /// Fetches the server ROM/core catalog from the games server (`GET <api_base>/roms`).
    pub fn fetch_remote_catalog(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        query: Option<&str>,
    ) -> Result<RemoteCatalog, String> {
        let base = api_base.trim_end_matches('/');
        let mut url = format!("{base}/roms");
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            let encoded: String = q
                .bytes()
                .map(|b| {
                    if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                        (b as char).to_string()
                    } else {
                        format!("%{b:02X}")
                    }
                })
                .collect();
            url.push_str(&format!("?q={encoded}"));
        }
        let mut req = ureq::get(&url);
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req
            .call()
            .map_err(|e| format!("catalog request failed ({url}): {e}"))?;
        let text = resp
            .into_string()
            .map_err(|e| format!("read catalog body: {e}"))?;
        serde_json::from_str::<RemoteCatalog>(&text)
            .map_err(|e| format!("parse catalog json: {e}"))
    }

    /// Lists currently active Online Mode rollback netplay rooms (`GET <api_base>/rooms`).
    pub fn fetch_remote_rooms(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
    ) -> Result<Vec<RemoteOnlineRoom>, String> {
        let url = format!("{}/rooms", api_base.trim_end_matches('/'));
        let mut req = ureq::get(&url);
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req
            .call()
            .map_err(|e| format!("rooms request failed: {e}"))?;
        let text = resp
            .into_string()
            .map_err(|e| format!("read rooms body: {e}"))?;
        let val: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("parse rooms json: {e}"))?;
        let rooms = val
            .get("rooms")
            .cloned()
            .unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
        serde_json::from_value(rooms).map_err(|e| format!("decode rooms: {e}"))
    }

    /// Registers an active Online Mode rollback room on the `games` bot (`POST <api_base>/rooms`).
    /// Pass `room_id` so the WebRTC signaling room ID (`/party/emu/ws?room=<id>`) matches the
    /// published directory room ID (e.g. deterministic `lobby-<lobby_id>` inside a Voice Lobby).
    #[allow(clippy::too_many_arguments)]
    pub fn publish_online_room(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        room_id: Option<&str>,
        rom_id: Option<&str>,
        rom_title: &str,
        rom_sha256: &str,
        rom_filename: Option<&str>,
        core_id: &str,
        core_sha256: &str,
        host_addr: &str,
        webrtc_signaling: bool,
        current_frame: u64,
        input_delay: u32,
    ) -> Result<RemoteOnlineRoom, String> {
        let url = format!("{}/rooms", api_base.trim_end_matches('/'));
        let mut req = ureq::post(&url).set("Content-Type", "application/json");
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let mut payload = serde_json::json!({
            "rom_id": rom_id,
            "rom_title": rom_title,
            "rom_sha256": rom_sha256,
            "rom_filename": rom_filename,
            "core_id": core_id,
            "core_sha256": core_sha256,
            "host_addr": host_addr,
            "webrtc_signaling": webrtc_signaling,
            "current_frame": current_frame,
            "input_delay": input_delay,
        });
        if let Some(id) = room_id.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("id".into(), serde_json::Value::String(id.to_string()));
            }
        }
        let resp = req
            .send_string(&payload.to_string())
            .map_err(|e| format!("publish room failed: {e}"))?;
        let text = resp
            .into_string()
            .map_err(|e| format!("read publish room response: {e}"))?;
        serde_json::from_str(&text).map_err(|e| format!("parse room response: {e}"))
    }

    /// Uploads the host's currently loaded ROM ephemerally to the room relay
    /// (`PUT <api_base>/rooms/<room_id>/rom`) so joining peers don't need their own copy.
    pub fn upload_shared_room_rom(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        room_id: &str,
        rom_path: &Path,
    ) -> Result<String, String> {
        let meta = std::fs::metadata(rom_path)
            .map_err(|e| format!("stat {}: {e}", rom_path.display()))?;
        if meta.len() == 0 || meta.len() > 64 * 1024 * 1024 {
            return Err("ROM exceeds 64 MB room share limit".into());
        }
        let bytes = std::fs::read(rom_path)
            .map_err(|e| format!("read {}: {e}", rom_path.display()))?;
        let filename = rom_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("shared.rom");
        let url = format!(
            "{}/rooms/{}/rom?filename={}",
            api_base.trim_end_matches('/'),
            url_encode(room_id),
            url_encode(filename),
        );
        let mut req = ureq::put(&url).set("Content-Type", "application/octet-stream");
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req
            .send_bytes(&bytes)
            .map_err(|e| format!("share room ROM failed: {e}"))?;
        let text = resp
            .into_string()
            .map_err(|e| format!("read share ROM response: {e}"))?;
        let val: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("parse share ROM response: {e}"))?;
        Ok(val
            .get("sha256")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string())
    }

    /// Downloads the host's ephemerally shared ROM for `room_id` into `shared_roms_dir`
    /// and verifies its SHA-256 hash so both players run bit-identical ROMs.
    pub fn download_shared_room_rom(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        room_id: &str,
        filename_hint: Option<&str>,
        expected_sha256: Option<&str>,
    ) -> Result<(PathBuf, String), String> {
        let url = format!(
            "{}/rooms/{}/rom",
            api_base.trim_end_matches('/'),
            url_encode(room_id),
        );
        let raw_name = filename_hint
            .and_then(|s| Path::new(s).file_name())
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("shared.rom");
        let short_sha = expected_sha256
            .filter(|s| !s.is_empty())
            .map(|s| &s[..s.len().min(12)])
            .unwrap_or("room");
        let cached_name = format!("{short_sha}__{raw_name}");
        self.download_verified_with_auth(
            &url,
            bearer_token,
            &self.shared_roms_dir,
            &cached_name,
            expected_sha256,
        )
    }

    pub fn delete_online_room(&self, api_base: &str, bearer_token: Option<&str>, room_id: &str) {
        let url = format!("{}/rooms/{room_id}", api_base.trim_end_matches('/'));
        let mut req = ureq::delete(&url);
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let _ = req.call();
    }

    // ── Shared Friend-Group Save Drives (`.srm`) & Cloud Savestate Bookmarks ──

    pub fn fetch_drive_sram(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        drive_id: &str,
        rom_sha256: &str,
    ) -> Option<Vec<u8>> {
        let url = format!(
            "{}/saves/{drive_id}/{rom_sha256}",
            api_base.trim_end_matches('/')
        );
        let mut req = ureq::get(&url);
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req.call().ok()?;
        let mut bytes = Vec::new();
        resp.into_reader().read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }

    pub fn upload_drive_sram(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        drive_id: &str,
        rom_sha256: &str,
        sram: &[u8],
    ) -> Result<(), String> {
        let local_path = self.sram_path(drive_id, rom_sha256);
        let _ = std::fs::write(&local_path, sram);
        let url = format!(
            "{}/saves/{drive_id}/{rom_sha256}",
            api_base.trim_end_matches('/')
        );
        let mut req = ureq::put(&url).set("Content-Type", "application/octet-stream");
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        req.send_bytes(sram)
            .map_err(|e| format!("upload sram failed: {e}"))?;
        Ok(())
    }

    pub fn list_cloud_states(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        drive_id: &str,
        rom_sha256: &str,
    ) -> Result<Vec<CloudStateSlot>, String> {
        let url = format!(
            "{}/states/{drive_id}/{rom_sha256}",
            api_base.trim_end_matches('/')
        );
        let mut req = ureq::get(&url);
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req.call().map_err(|e| format!("list states: {e}"))?;
        let text = resp.into_string().map_err(|e| e.to_string())?;
        let val: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let arr = val
            .get("slots")
            .cloned()
            .unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
        serde_json::from_value(arr).map_err(|e| e.to_string())
    }

    pub fn upload_cloud_state(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        drive_id: &str,
        rom_sha256: &str,
        slot: u8,
        label: &str,
        raw_state: &[u8],
    ) -> Result<CloudStateSlot, String> {
        let zst = zstd::bulk::compress(raw_state, 4).unwrap_or_else(|_| raw_state.to_vec());
        let url = format!(
            "{}/states/{drive_id}/{rom_sha256}/{slot}?label={}",
            api_base.trim_end_matches('/'),
            url_encode(label)
        );
        let mut req = ureq::put(&url).set("Content-Type", "application/octet-stream");
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req
            .send_bytes(&zst)
            .map_err(|e| format!("upload state failed: {e}"))?;
        let text = resp.into_string().map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    pub fn download_cloud_state(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        drive_id: &str,
        rom_sha256: &str,
        slot: u8,
    ) -> Result<Vec<u8>, String> {
        let url = format!(
            "{}/states/{drive_id}/{rom_sha256}/{slot}",
            api_base.trim_end_matches('/')
        );
        let mut req = ureq::get(&url);
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req.call().map_err(|e| format!("download state: {e}"))?;
        let mut zst = Vec::new();
        resp.into_reader()
            .read_to_end(&mut zst)
            .map_err(|e| e.to_string())?;
        Ok(zstd::bulk::decompress(&zst, 32 * 1024 * 1024).unwrap_or(zst))
    }

    // ── Retro Trophies & Replay Vault ──

    pub fn fetch_trophy_rules(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
    ) -> Vec<crate::trophies::TrophyRule> {
        let url = format!("{}/trophies", api_base.trim_end_matches('/'));
        let mut req = ureq::get(&url);
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let Ok(resp) = req.call() else {
            return Vec::new();
        };
        let Ok(text) = resp.into_string() else {
            return Vec::new();
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Vec::new();
        };
        val.get("rules")
            .and_then(|r| serde_json::from_value(r.clone()).ok())
            .unwrap_or_default()
    }

    pub fn report_trophy_unlock(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        unlock: &crate::trophies::TrophyUnlock,
        rom_title: &str,
        rom_sha256: &str,
        core_id: &str,
    ) {
        let url = format!("{}/trophies", api_base.trim_end_matches('/'));
        let mut req = ureq::post(&url).set("Content-Type", "application/json");
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let body = serde_json::json!({
            "trophy_id": unlock.trophy_id,
            "title": unlock.title,
            "description": unlock.description,
            "rom_title": rom_title,
            "rom_sha256": rom_sha256,
            "core_id": core_id,
        });
        let _ = req.send_string(&body.to_string());
    }

    pub fn list_remote_replays(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
    ) -> Result<Vec<RemoteReplayEntry>, String> {
        let url = format!("{}/replays", api_base.trim_end_matches('/'));
        let mut req = ureq::get(&url);
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req.call().map_err(|e| format!("list replays: {e}"))?;
        let text = resp.into_string().map_err(|e| e.to_string())?;
        let val: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let arr = val
            .get("replays")
            .cloned()
            .unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
        serde_json::from_value(arr).map_err(|e| e.to_string())
    }

    pub fn upload_remote_replay(
        &self,
        api_base: &str,
        bearer_token: Option<&str>,
        title: &str,
        replay: &crate::replay::ReplayFile,
    ) -> Result<RemoteReplayEntry, String> {
        let blob = replay.to_bytes()?;
        // Also save local copy into `~/.tawks/emu/replays/`
        let safe: String = title
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .take(48)
            .collect();
        let _ = std::fs::write(self.replays_dir.join(format!("{safe}.temu")), &blob);

        let url = format!(
            "{}/replays?title={}&rom_title={}&rom_sha256={}&core_id={}&total_frames={}",
            api_base.trim_end_matches('/'),
            url_encode(title),
            url_encode(&replay.rom_title),
            url_encode(&replay.rom_sha256),
            url_encode(&replay.core_id),
            replay.total_frames
        );
        let mut req = ureq::post(&url).set("Content-Type", "application/octet-stream");
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req
            .send_bytes(&blob)
            .map_err(|e| format!("upload replay: {e}"))?;
        let text = resp.into_string().map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    pub fn download_remote_replay(
        &self,
        download_url: &str,
        bearer_token: Option<&str>,
    ) -> Result<crate::replay::ReplayFile, String> {
        let mut req = ureq::get(download_url);
        if let Some(tok) = bearer_token.filter(|t| !t.trim().is_empty()) {
            req = req.set("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req.call().map_err(|e| format!("download replay: {e}"))?;
        let mut bytes = Vec::new();
        resp.into_reader()
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        crate::replay::ReplayFile::from_bytes(&bytes)
    }

    /// Path for a game's local battery SRAM / Memory Card save on a given drive (`"public"` or group id).
    pub fn sram_path(&self, drive_id: &str, rom_sha256: &str) -> PathBuf {
        let safe_drive: String = drive_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let short = &rom_sha256[..rom_sha256.len().min(24)];
        self.saves_dir.join(format!("{safe_drive}__{short}.srm"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn zip_rom_platform_detection_inspects_archive_entries_not_arcade() {
        let dir = std::env::temp_dir().join(format!("tawks-emu-zip-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let make_zip = |zip_name: &str, inner_name: &str| -> PathBuf {
            let p = dir.join(zip_name);
            let f = std::fs::File::create(&p).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file(inner_name, zip::write::FileOptions::default())
                .unwrap();
            zw.write_all(b"dummy rom bytes").unwrap();
            zw.finish().unwrap();
            p
        };

        let snes_zip = make_zip("Super Mario Kart (USA).zip", "Super Mario Kart (USA).sfc");
        let n64_zip = make_zip("Wave Race 64.zip", "Wave Race 64.z64");
        let gba_zip = make_zip("Advance Wars.zip", "Advance Wars.gba");
        let arcade_zip = make_zip("sf2.zip", "sf2_29a.bin.rom");

        assert_eq!(
            ConsolePlatform::detect_for_path(&snes_zip),
            Some(ConsolePlatform::Snes)
        );
        assert_eq!(
            ConsolePlatform::detect_for_path(&n64_zip),
            Some(ConsolePlatform::N64)
        );
        assert_eq!(
            ConsolePlatform::detect_for_path(&gba_zip),
            Some(ConsolePlatform::Gba)
        );
        assert_eq!(
            ConsolePlatform::detect_for_path(&arcade_zip),
            Some(ConsolePlatform::Arcade)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
