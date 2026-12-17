//! Production-first Tawks `rspc` API client, persistent session store, and auto-auth.
//!
//! Target resolution order:
//!   1. `TAWKS_OFFLINE=1` -> offline preview mode
//!   2. `TAWKS_API_URL` env var -> explicit API URL
//!   3. `TAWKS_ENV=local` -> auto-discover local `scripts/dev/stack.sh` slot (e.g. `forma`)
//!   4. Saved `~/.config/forma-tawks/session.json` `api_url` (if set)
//!   5. Default: LIVE PRODUCTION Tawks (`https://rspc.tawks.app`, `wss://events.tawks.app`, `wss://soundhouse.tawks.app/soundhouse`)!

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub const PROD_API_URL: &str = "https://rspc.tawks.app";
pub const PROD_EVENTS_URL: &str = "wss://events.tawks.app/";
pub const PROD_SOUNDHOUSE_URL: &str = "wss://soundhouse.tawks.app/soundhouse";
pub const PROD_WEB_URL: &str = "https://tawks.app";
pub const USER_AGENT: &str = "TawksForma/1.0";

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct StackEndpoints {
    pub stack_name: Option<String>,
    pub tawks_db: String,
    pub workflows_db: String,
    pub api_url: Option<String>,
    pub events_url: Option<String>,
    pub soundhouse_url: Option<String>,
    pub web_url: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SavedSession {
    #[serde(default)]
    pub api_url: Option<String>,
    #[serde(default)]
    pub events_url: Option<String>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub is_guest: bool,
}

static ENDPOINTS: OnceLock<StackEndpoints> = OnceLock::new();
static ACCESS_TOKEN: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static REFRESH_TOKEN: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static AUTH_REFRESH_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static IS_GUEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SUPPRESS_LIVE_MUTATIONS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static RUNTIME_API_OVERRIDE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static DEV_USER_OVERRIDE: OnceLock<Mutex<Option<String>>> = OnceLock::new();

/// Suppresses live `POST /rspc/*` mutations during automated E2E sweeps so tests never
/// mutate the signed-in user's real production follows, settings, or hubs.
pub fn set_mutations_suppressed(suppressed: bool) {
    SUPPRESS_LIVE_MUTATIONS.store(suppressed, std::sync::atomic::Ordering::SeqCst);
}

pub fn is_guest_session() -> bool {
    let _ = access_token();
    IS_GUEST.load(std::sync::atomic::Ordering::Relaxed)
}

/// Per-user private data directory (`FORMA_DATA_DIR`, `$HOME/.config/forma-tawks`, or `$XDG_DATA_HOME/forma-tawks`).
pub fn data_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("FORMA_DATA_DIR") {
        if !dir.trim().is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return Some(PathBuf::from(home).join(".config/forma-tawks"));
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            return Some(PathBuf::from(xdg).join("forma-tawks"));
        }
    }
    // Mobile sandbox fallback (Android / iOS when HOME is unset)
    Some(std::env::temp_dir().join("forma-tawks"))
}

fn session_path() -> Option<PathBuf> {
    Some(data_dir()?.join("session.json"))
}

pub fn load_saved_session() -> Option<SavedSession> {
    let path = session_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_session(session: &SavedSession) -> Result<(), String> {
    if std::env::var("FORMA_PARITY_PORT")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        // Never overwrite the user's real session.json during automated parity captures.
        return Ok(());
    }
    let path = session_path().ok_or_else(|| "HOME not set".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    let data = serde_json::to_string_pretty(session).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        f.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(&tmp, data).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[allow(dead_code)]
pub fn clear_saved_session() {
    if let Some(path) = session_path() {
        let _ = std::fs::remove_file(path);
    }
    if let Ok(mut g) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    if let Ok(mut g) = REFRESH_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    if let Ok(mut g) = DEV_USER_OVERRIDE.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    IS_GUEST.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Apply a new Bearer token (and optional custom API URL) at runtime and persist to session.json.
pub fn apply_session_token(api_url: Option<String>, token: String, username: Option<String>) {
    if let Some(u) = api_url.as_ref().filter(|s| !s.trim().is_empty()) {
        if let Ok(mut g) = RUNTIME_API_OVERRIDE.get_or_init(|| Mutex::new(None)).lock() {
            *g = Some(u.trim().trim_end_matches('/').to_string());
        }
    }
    if let Ok(mut g) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(token.clone());
    }
    IS_GUEST.store(false, std::sync::atomic::Ordering::Relaxed);
    let _ = save_session(&SavedSession {
        api_url,
        events_url: events_ws_url(),
        access_token: Some(token),
        refresh_token: None,
        username,
        is_guest: false,
    });
}

/// Extract a 12-char device link code from either a bare code or a full `https://tawks.app/link/<code>` URL.
fn extract_device_link_code(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(idx) = trimmed.find("/link/") {
        let after = &trimmed[idx + "/link/".len()..];
        let seg = after
            .split(&['?', '#', '/'][..])
            .next()
            .unwrap_or("")
            .trim();
        if !seg.is_empty() {
            return seg.to_ascii_lowercase();
        }
    }
    trimmed.to_ascii_lowercase()
}

fn percent_decode_str(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &input[i + 1..i + 3];
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Redeem a one-time Device Link code (or full `/link/<code>` URL or `tawks://auth/...` deep link)
/// generated from Settings -> Account on tawks.app!
pub fn redeem_device_link_code(code: &str) -> Result<String, String> {
    let raw = code.trim();
    if raw.is_empty() {
        return Err("Paste a link URL or code from tawks.app".into());
    }
    let api = api_base_url().ok_or_else(|| "No API URL configured".to_string())?;

    // Also accept a `tawks://auth/<percent-encoded JSON>` deep link directly!
    if let Some(rest) = raw
        .strip_prefix("tawks://auth/")
        .or_else(|| raw.strip_prefix("intent://auth/"))
    {
        let encoded = rest
            .split('#')
            .next()
            .unwrap_or(rest)
            .trim()
            .trim_end_matches('/');
        let decoded = percent_decode_str(encoded);
        let parsed: Value = serde_json::from_str(&decoded)
            .map_err(|_| "Could not read tokens from tawks://auth/ link".to_string())?;
        let access = parsed
            .get("access_token")
            .or_else(|| parsed.get("token"))
            .and_then(|v| v.as_str())
            .ok_or("Missing access_token in auth link")?
            .to_string();
        let refresh = parsed
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .map(String::from);
        if let Ok(mut g) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
            *g = Some(access.clone());
        }
        if let Ok(mut g) = REFRESH_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
            *g = refresh.clone();
        }
        IS_GUEST.store(false, std::sync::atomic::Ordering::Relaxed);
        let uname = fetch_whoami()
            .and_then(|w| w.pointer("/user/username").and_then(|v| v.as_str()).map(String::from));
        let _ = save_session(&SavedSession {
            api_url: Some(api),
            events_url: events_ws_url(),
            access_token: Some(access),
            refresh_token: refresh,
            username: uname.clone(),
            is_guest: false,
        });
        return Ok(uname.unwrap_or_else(|| "Signed in".into()));
    }

    let clean = extract_device_link_code(raw);
    if clean.is_empty() {
        return Err("Paste a link URL or code from tawks.app".into());
    }
    let url = format!("{api}/rspc/auth_device_link_redeem");
    let body: Value = match http_agent()
        .post(&url)
        .set("User-Agent", USER_AGENT)
        .set("Content-Type", "application/json")
        .send_json(json!({ "code": clean }))
    {
        Ok(resp) => resp.into_json().map_err(|e| e.to_string())?,
        Err(ureq::Error::Status(status, resp)) => {
            if let Ok(err_json) = resp.into_json::<Value>() {
                let msg = err_json
                    .pointer("/result/data/message")
                    .or_else(|| err_json.pointer("/error/message"))
                    .or_else(|| err_json.get("message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("That link has expired or was already used.");
                return Err(msg.to_string());
            }
            return Err(format!("Redeem failed (HTTP {status})"));
        }
        Err(e) => return Err(format!("Redeem failed: {e}")),
    };
    if body.pointer("/result/type").and_then(|v| v.as_str()) != Some("response") {
        let msg = body
            .pointer("/result/data/message")
            .and_then(|v| v.as_str())
            .unwrap_or("That link has expired or was already used.");
        return Err(msg.to_string());
    }
    let data = body.pointer("/result/data").ok_or("Missing token data")?;
    let access = data
        .get("access_token")
        .or_else(|| data.get("token"))
        .and_then(|v| v.as_str())
        .ok_or("Missing access_token")?
        .to_string();
    let refresh = data
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(String::from);

    if let Ok(mut g) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(access.clone());
    }
    if let Ok(mut g) = REFRESH_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = refresh.clone();
    }
    IS_GUEST.store(false, std::sync::atomic::Ordering::Relaxed);
    let uname = fetch_whoami()
        .and_then(|w| w.pointer("/user/username").and_then(|v| v.as_str()).map(String::from));
    let _ = save_session(&SavedSession {
        api_url: Some(api),
        events_url: events_ws_url(),
        access_token: Some(access),
        refresh_token: refresh,
        username: uname.clone(),
        is_guest: false,
    });
    Ok(uname.unwrap_or_else(|| "Signed in".into()))
}

/// Extract an invite code from a bare code, `/accept-invite/<code>`, `tawks://accept-invite/<code>`,
/// or `/signup?invite=<code>` URL.
pub fn extract_invite_code(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(idx) = trimmed.find("/accept-invite/") {
        let after = &trimmed[idx + "/accept-invite/".len()..];
        let seg = after
            .split(&['?', '#', '/'][..])
            .next()
            .unwrap_or("")
            .trim();
        if !seg.is_empty() {
            return seg.to_string();
        }
    }
    if let Some(idx) = trimmed.find("invite=") {
        let after = &trimmed[idx + "invite=".len()..];
        let seg = after
            .split(&['&', '#', '/'][..])
            .next()
            .unwrap_or("")
            .trim();
        if !seg.is_empty() {
            return percent_decode_str(seg);
        }
    }
    trimmed.trim_matches('/').to_string()
}

/// Resolve an invite code or invite URL against the active API (`invite_resolve`).
pub fn resolve_invite(code_or_url: &str) -> Result<Value, String> {
    let clean = extract_invite_code(code_or_url);
    if clean.is_empty() {
        return Err("Paste an invite link or code.".into());
    }
    let api = api_base_url().ok_or_else(|| "No API URL configured".to_string())?;
    let encoded = percent_encode(&format!("\"{clean}\""));
    let url = format!("{api}/rspc/invite_resolve?input={encoded}");
    let body: Value = match http_agent()
        .get(&url)
        .set("User-Agent", USER_AGENT)
        .call()
    {
        Ok(resp) => resp.into_json().map_err(|e| e.to_string())?,
        Err(ureq::Error::Status(status, resp)) => {
            if let Ok(err_json) = resp.into_json::<Value>() {
                let msg = err_json
                    .pointer("/result/data/message")
                    .or_else(|| err_json.pointer("/error/message"))
                    .or_else(|| err_json.get("message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("That invite link isn't valid anymore.");
                return Err(msg.to_string());
            }
            return Err(format!("Invite check failed (HTTP {status})"));
        }
        Err(e) => return Err(format!("Invite check failed: {e}")),
    };
    if body.pointer("/result/type").and_then(|v| v.as_str()) != Some("response") {
        let msg = body
            .pointer("/result/data/message")
            .and_then(|v| v.as_str())
            .unwrap_or("That invite link isn't valid anymore.");
        return Err(msg.to_string());
    }
    body.pointer("/result/data")
        .cloned()
        .ok_or_else(|| "Missing invite data".to_string())
}

/// Dev-stack-only account creation without a passkey (`registration_dev`), redeeming `code_or_url`
/// and signing Forma in as the brand-new account. Production servers reject this with 403.
pub fn register_with_invite_dev(username: &str, code_or_url: &str) -> Result<String, String> {
    let uname = username.trim();
    if uname.is_empty() {
        return Err("Pick a screen name".into());
    }
    let clean = extract_invite_code(code_or_url);
    if clean.is_empty() {
        return Err("Paste an invite link or code".into());
    }
    let api = api_base_url().ok_or_else(|| "No API URL configured".to_string())?;
    let url = format!("{api}/rspc/registration_dev");
    let body: Value = match http_agent()
        .post(&url)
        .set("User-Agent", USER_AGENT)
        .set("Content-Type", "application/json")
        .send_json(json!({ "username": uname, "invite_code": clean }))
    {
        Ok(resp) => resp.into_json().map_err(|e| e.to_string())?,
        Err(ureq::Error::Status(status, resp)) => {
            if let Ok(err_json) = resp.into_json::<Value>() {
                let msg = err_json
                    .pointer("/result/data/message")
                    .or_else(|| err_json.pointer("/error/message"))
                    .or_else(|| err_json.get("message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Could not create account.");
                return Err(msg.to_string());
            }
            return Err(format!("Sign up failed (HTTP {status})"));
        }
        Err(e) => return Err(format!("Sign up failed: {e}")),
    };
    if body.pointer("/result/type").and_then(|v| v.as_str()) != Some("response") {
        let msg = body
            .pointer("/result/data/message")
            .and_then(|v| v.as_str())
            .unwrap_or("Could not create account.");
        return Err(msg.to_string());
    }
    let data = body.pointer("/result/data").ok_or("Missing token data")?;
    let access = data
        .get("access_token")
        .or_else(|| data.get("token"))
        .and_then(|v| v.as_str())
        .ok_or("Missing access_token")?
        .to_string();
    let refresh = data
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(String::from);

    if let Ok(mut g) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(access.clone());
    }
    if let Ok(mut g) = REFRESH_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = refresh.clone();
    }
    IS_GUEST.store(false, std::sync::atomic::Ordering::Relaxed);
    let resolved_name = fetch_whoami()
        .and_then(|w| w.pointer("/user/username").and_then(|v| v.as_str()).map(String::from))
        .unwrap_or_else(|| uname.to_string());
    let _ = save_session(&SavedSession {
        api_url: Some(api),
        events_url: events_ws_url(),
        access_token: Some(access),
        refresh_token: refresh,
        username: Some(resolved_name.clone()),
        is_guest: false,
    });
    Ok(resolved_name)
}

/// Sign out of the current session and mint a fresh production guest session.
#[allow(dead_code)]
pub fn sign_out_to_guest() -> bool {
    let refresh_tok = REFRESH_TOKEN
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .or_else(|| load_saved_session().and_then(|s| s.refresh_token));
    if let Some(rt) = refresh_tok.filter(|s| !s.is_empty()) {
        let _ = rspc_mutation("auth_sign_out", &json!(rt));
    }
    clear_saved_session();
    access_token().is_some()
}

/// Switch active local dev stack user (e.g. `dazed`, `bobx`, `sallyballz56`, `kenji`) and mint a fresh JWT.
#[allow(dead_code)]
pub fn switch_dev_user(username: &str) -> bool {
    let trimmed = username.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Ok(mut g) = DEV_USER_OVERRIDE.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(trimmed.to_string());
    }
    if let Ok(mut g) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    if let Ok(mut g) = REFRESH_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    if let Some(tok) = access_token() {
        let _ = save_session(&SavedSession {
            api_url: api_base_url(),
            events_url: events_ws_url(),
            access_token: Some(tok),
            refresh_token: None,
            username: Some(trimmed.to_string()),
            is_guest: false,
        });
        true
    } else {
        false
    }
}

fn detect_forma_slot() -> Option<(String, u16)> {
    if std::env::var("TAWKS_OFFLINE").ok().as_deref() == Some("1") {
        return None;
    }
    let home = std::env::var("HOME").ok()?;
    let state_dir = PathBuf::from(home).join(".local/state/tawks-dev-stacks");
    let preferred = std::env::var("TAWKS_STACK_NAME").unwrap_or_else(|_| "forma".into());
    let slot_file = state_dir.join(format!("{preferred}.slot"));
    let raw = std::fs::read_to_string(&slot_file).ok()?;
    let slot: u16 = raw.trim().parse().ok()?;
    let api_port = 20000 + slot * 100;
    if std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], api_port)),
        Duration::from_millis(80),
    )
    .is_ok()
    {
        Some((preferred, slot))
    } else {
        None
    }
}

fn derive_ws_url(api: &str, suffix: &str) -> String {
    let trimmed = api.trim_end_matches('/');
    if trimmed.eq_ignore_ascii_case(PROD_API_URL) {
        return if suffix.contains("soundhouse") {
            PROD_SOUNDHOUSE_URL.to_string()
        } else {
            PROD_EVENTS_URL.to_string()
        };
    }
    if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}{suffix}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}{suffix}")
    } else {
        format!("ws://{trimmed}{suffix}")
    }
}

pub fn endpoints() -> &'static StackEndpoints {
    ENDPOINTS.get_or_init(|| {
        let offline = std::env::var("TAWKS_OFFLINE").ok().as_deref() == Some("1");
        let env_tawks = std::env::var("DATABASE_URL").ok();
        let env_wf = std::env::var("WORKFLOW_DATABASE_URL").ok();
        let want_local = std::env::var("TAWKS_ENV")
            .ok()
            .map(|v| v.eq_ignore_ascii_case("local"))
            .unwrap_or(false);

        if offline {
            return StackEndpoints {
                stack_name: None,
                tawks_db: env_tawks.unwrap_or_default(),
                workflows_db: env_wf.unwrap_or_default(),
                api_url: None,
                events_url: None,
                soundhouse_url: None,
                web_url: None,
            };
        }

        if let Ok(env_api) = std::env::var("TAWKS_API_URL") {
            let trimmed = env_api.trim().trim_end_matches('/').to_string();
            if !trimmed.is_empty() {
                let events = std::env::var("TAWKS_EVENTS_URL")
                    .ok()
                    .unwrap_or_else(|| derive_ws_url(&trimmed, "/events"));
                let soundhouse = std::env::var("TAWKS_SOUNDHOUSE_URL")
                    .ok()
                    .unwrap_or_else(|| derive_ws_url(&trimmed, "/soundhouse"));
                let web = std::env::var("TAWKS_WEB_URL")
                    .ok()
                    .map(|u| u.trim().trim_end_matches('/').to_string())
                    .filter(|u| !u.is_empty())
                    .unwrap_or_else(|| PROD_WEB_URL.to_string());
                return StackEndpoints {
                    stack_name: None,
                    tawks_db: env_tawks.unwrap_or_default(),
                    workflows_db: env_wf.unwrap_or_default(),
                    api_url: Some(trimmed),
                    events_url: Some(events),
                    soundhouse_url: Some(soundhouse),
                    web_url: Some(web),
                };
            }
        }

        if want_local {
            if let Some((name, slot)) = detect_forma_slot() {
                let base = 20000 + slot * 100;
                return StackEndpoints {
                    stack_name: Some(name),
                    tawks_db: env_tawks.unwrap_or_default(),
                    workflows_db: env_wf.unwrap_or_default(),
                    api_url: Some(format!("http://127.0.0.1:{base}")),
                    events_url: Some(format!("ws://127.0.0.1:{}", base + 20)),
                    soundhouse_url: Some(format!("ws://127.0.0.1:{}/soundhouse", base + 50)),
                    web_url: Some(format!("http://127.0.0.1:{}", base + 70)),
                };
            }
        }

        // Check saved session custom API URL (ignore localhost if user didn't ask for local)
        let saved_api = load_saved_session()
            .and_then(|s| s.api_url)
            .filter(|u| !u.trim().is_empty() && !u.contains("127.0.0.1") && !u.contains("localhost"));
        let api = saved_api.unwrap_or_else(|| PROD_API_URL.to_string());
        let events = std::env::var("TAWKS_EVENTS_URL")
            .ok()
            .unwrap_or_else(|| derive_ws_url(&api, "/events"));
        let soundhouse = std::env::var("TAWKS_SOUNDHOUSE_URL")
            .ok()
            .unwrap_or_else(|| derive_ws_url(&api, "/soundhouse"));

        StackEndpoints {
            stack_name: None,
            tawks_db: env_tawks.unwrap_or_default(),
            workflows_db: env_wf.unwrap_or_default(),
            api_url: Some(api),
            events_url: Some(events),
            soundhouse_url: Some(soundhouse),
            web_url: Some(PROD_WEB_URL.into()),
        }
    })
}

pub fn is_production_api() -> bool {
    api_base_url()
        .map(|u| u.contains("tawks.app"))
        .unwrap_or(false)
}

pub fn tawks_db_url() -> &'static str {
    &endpoints().tawks_db
}

pub fn workflows_db_url() -> &'static str {
    &endpoints().workflows_db
}

pub fn api_base_url() -> Option<String> {
    if let Ok(g) = RUNTIME_API_OVERRIDE.get_or_init(|| Mutex::new(None)).lock() {
        if let Some(u) = g.as_ref() {
            return Some(u.clone());
        }
    }
    endpoints().api_url.clone()
}

pub fn web_base_url() -> String {
    if let Some(u) = endpoints().web_url.as_deref() {
        let trimmed = u.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    PROD_WEB_URL.to_string()
}

pub fn events_ws_url() -> Option<String> {
    if let Ok(g) = RUNTIME_API_OVERRIDE.get_or_init(|| Mutex::new(None)).lock() {
        if let Some(u) = g.as_ref() {
            return Some(derive_ws_url(u, "/events"));
        }
    }
    endpoints().events_url.clone()
}

pub fn soundhouse_ws_url() -> Option<String> {
    if let Ok(g) = RUNTIME_API_OVERRIDE.get_or_init(|| Mutex::new(None)).lock() {
        if let Some(u) = g.as_ref() {
            return Some(derive_ws_url(u, "/soundhouse"));
        }
    }
    endpoints().soundhouse_url.clone()
}

pub fn is_live_api() -> bool {
    api_base_url().is_some() && access_token().is_some()
}

pub fn psql_query(db_url: &str, sql: &str) -> Option<String> {
    // Never touch local Postgres when connected to production, offline, or unconfigured.
    if db_url.trim().is_empty()
        || is_production_api()
        || std::env::var("TAWKS_OFFLINE").ok().as_deref() == Some("1")
    {
        return None;
    }
    let out = Command::new("psql")
        .args([db_url, "-t", "-A", "-c", sql])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                let hi = b >> 4;
                let lo = b & 0x0f;
                out.push(if hi < 10 { (b'0' + hi) as char } else { (b'A' + hi - 10) as char });
                out.push(if lo < 10 { (b'0' + lo) as char } else { (b'A' + lo - 10) as char });
            }
        }
    }
    out
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_millis(8000))
        .build()
}

fn mint_anonymous_session(api: &str) -> Option<String> {
    let url = format!("{api}/rspc/auth_anonymous");
    let resp = http_agent()
        .post(&url)
        .set("User-Agent", USER_AGENT)
        .set("Content-Type", "application/json")
        .send_json(Value::Null)
        .ok()?;
    let body: Value = resp.into_json().ok()?;
    let token = body
        .pointer("/result/data/token")
        .or_else(|| body.pointer("/result/data/access_token"))
        .and_then(|v| v.as_str())?
        .to_string();
    IS_GUEST.store(true, std::sync::atomic::Ordering::Relaxed);
    // Persist guest token in non-test runs so daily streaks & puzzle progress survive restarts!
    if !cfg!(test) {
        let _ = save_session(&SavedSession {
            api_url: Some(api.to_string()),
            events_url: events_ws_url(),
            access_token: Some(token.clone()),
            refresh_token: None,
            username: None,
            is_guest: true,
        });
    }
    Some(token)
}

fn refresh_saved_token(api: &str, refresh: &str) -> Option<(String, Option<String>)> {
    let encoded = percent_encode(&format!("\"{refresh}\""));
    let url = format!("{api}/rspc/auth_refresh_token?input={encoded}");
    let resp = http_agent()
        .get(&url)
        .set("User-Agent", USER_AGENT)
        .call()
        .ok()?;
    let body: Value = resp.into_json().ok()?;
    let access = body
        .pointer("/result/data/access_token")
        .and_then(|v| v.as_str())?
        .to_string();
    let next_refresh = body
        .pointer("/result/data/refresh_token")
        .and_then(|v| v.as_str())
        .map(String::from);
    Some((access, next_refresh))
}

fn mint_access_token_inner(skip_saved_access: bool) -> Option<String> {
    if let Ok(tok) = std::env::var("TAWKS_TOKEN") {
        let trimmed = tok.trim().to_string();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    let api = api_base_url()?;

    // 1. Local dev stack login if running in TAWKS_ENV=local
    let explicit_user = DEV_USER_OVERRIDE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone());
    if let Some(stack_name) = endpoints().stack_name.as_deref() {
        let repo_dir = std::env::var("TAWKS_MAIN_REPO")
            .unwrap_or_else(|_| "/tmp/fix-yule-shop".into());
        let dev_user = explicit_user
            .or_else(|| std::env::var("TAWKS_DEV_USER").ok())
            .unwrap_or_else(|| "dazed".into());
        if let Ok(out) = Command::new("bash")
            .arg("-c")
            .arg(format!(
                "cd '{repo_dir}' && STACK_NAME='{stack_name}' ./scripts/dev/stack.sh login '{dev_user}' --no-open"
            ))
            .output()
        {
            if let Ok(stdout) = String::from_utf8(out.stdout) {
                if let Some(refresh) = stdout
                    .split("refresh=")
                    .nth(1)
                    .and_then(|s| s.split_whitespace().next())
                    .and_then(|s| s.split('&').next())
                    .map(|s| s.trim().to_string())
                {
                    if let Some((access, next_ref)) = refresh_saved_token(&api, &refresh) {
                        if let Ok(mut g) = REFRESH_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
                            *g = Some(next_ref.unwrap_or(refresh));
                        }
                        IS_GUEST.store(false, std::sync::atomic::Ordering::Relaxed);
                        return Some(access);
                    }
                }
            }
        }
    }

    // 2. Saved session token matching current API URL (skip in tests so tests use fresh ephemeral guest)
    if !cfg!(test) {
        if let Some(saved) = load_saved_session() {
            let api_matches = saved
                .api_url
                .as_deref()
                .map(|u| u.trim_end_matches('/').eq_ignore_ascii_case(api.trim_end_matches('/')))
                .unwrap_or(true);
            if api_matches {
                if let Some(ref refresh) = saved.refresh_token.filter(|s| !s.is_empty()) {
                    if let Some((access, next_ref)) = refresh_saved_token(&api, refresh) {
                        let stored_refresh = next_ref.or_else(|| Some(refresh.clone()));
                        if let Ok(mut g) = REFRESH_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
                            *g = stored_refresh.clone();
                        }
                        IS_GUEST.store(saved.is_guest, std::sync::atomic::Ordering::Relaxed);
                        let _ = save_session(&SavedSession {
                            api_url: Some(api.clone()),
                            events_url: events_ws_url(),
                            access_token: Some(access.clone()),
                            refresh_token: stored_refresh,
                            username: saved.username.clone(),
                            is_guest: saved.is_guest,
                        });
                        return Some(access);
                    }
                }
                if !skip_saved_access {
                    if let Some(tok) = saved.access_token.filter(|s| !s.is_empty()) {
                        IS_GUEST.store(saved.is_guest, std::sync::atomic::Ordering::Relaxed);
                        return Some(tok);
                    }
                }
            }
        }
    }

    // 3. Auto-bootstrap a live anonymous guest session against production (or any live rspc server)!
    mint_anonymous_session(&api)
}

fn mint_access_token() -> Option<String> {
    mint_access_token_inner(false)
}

pub fn access_token() -> Option<String> {
    let lock = ACCESS_TOKEN.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().ok()?;
    if let Some(tok) = guard.as_ref() {
        return Some(tok.clone());
    }
    let minted = mint_access_token()?;
    *guard = Some(minted.clone());
    Some(minted)
}

/// Force-refresh or re-mint the cached access token after an HTTP 401 / JWT expiration.
/// Serialized via `AUTH_REFRESH_LOCK` so concurrent threads hitting 401 don't stampede-mint.
pub fn force_refresh_access_token(failed_token: Option<&str>) -> Option<String> {
    let _refresh_guard = AUTH_REFRESH_LOCK.get_or_init(|| Mutex::new(())).lock().ok()?;

    // If another thread already rotated ACCESS_TOKEN to a newer value, reuse it right away.
    if let Some(failed) = failed_token {
        if let Ok(guard) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
            if let Some(cur) = guard.as_ref() {
                if cur != failed {
                    return Some(cur.clone());
                }
            }
        }
    }

    let api = api_base_url()?;

    // 1. Fast path: rotate using in-memory REFRESH_TOKEN if we have one.
    let saved_refresh = REFRESH_TOKEN
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone());
    if let Some(ref_tok) = saved_refresh.filter(|s| !s.is_empty()) {
        if let Some((access, next_ref)) = refresh_saved_token(&api, &ref_tok) {
            let next_refresh = next_ref.or(Some(ref_tok));
            if let Ok(mut g) = REFRESH_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
                *g = next_refresh.clone();
            }
            if let Ok(mut g) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
                *g = Some(access.clone());
            }
            if !cfg!(test) && endpoints().stack_name.is_none() {
                let prev = load_saved_session();
                let _ = save_session(&SavedSession {
                    api_url: Some(api),
                    events_url: events_ws_url(),
                    access_token: Some(access.clone()),
                    refresh_token: next_refresh,
                    username: prev.as_ref().and_then(|s| s.username.clone()),
                    is_guest: IS_GUEST.load(std::sync::atomic::Ordering::Relaxed),
                });
            }
            return Some(access);
        }
    }

    // 2. Clear stale tokens and re-mint (local dev stack re-login, saved refresh, or fresh guest),
    // skipping the just-rejected saved access_token so we never loop on an expired JWT.
    if let Ok(mut g) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    if let Ok(mut g) = REFRESH_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    let minted = mint_access_token_inner(true)?;
    if let Ok(mut g) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(minted.clone());
    }
    Some(minted)
}

fn is_unauthorized_rspc_error(v: &Value) -> bool {
    if v.pointer("/result/type").and_then(|t| t.as_str()) != Some("error") {
        return false;
    }
    if v.pointer("/result/data/code").and_then(|c| c.as_i64()) == Some(401) {
        return true;
    }
    v.pointer("/result/data/message")
        .and_then(|m| m.as_str())
        .map(|m| {
            let l = m.to_ascii_lowercase();
            l.contains("unauthorized") || l.contains("token expired") || l.contains("invalid token")
        })
        .unwrap_or(false)
}

/// Execute an authenticated `rspc` GET query and return `/result/data` on success.
/// Automatically refreshes expired JWTs and retries once on HTTP 401 or rspc Unauthorized errors.
pub fn rspc_query(proc_name: &str, input: Option<&Value>) -> Option<Value> {
    let api = api_base_url()?;
    let url = match input {
        Some(v) => {
            let encoded = percent_encode(&v.to_string());
            format!("{api}/rspc/{proc_name}?input={encoded}")
        }
        None => format!("{api}/rspc/{proc_name}?input=null"),
    };
    let mut token = access_token()?;
    for attempt in 0..2 {
        let resp = match http_agent()
            .get(&url)
            .set("User-Agent", USER_AGENT)
            .set("Authorization", &format!("Bearer {token}"))
            .call()
        {
            Ok(r) => r,
            Err(ureq::Error::Status(401, _)) if attempt == 0 => {
                if let Some(fresh) = force_refresh_access_token(Some(&token)) {
                    token = fresh;
                    continue;
                }
                return None;
            }
            Err(ureq::Error::Status(code, r)) => {
                let body = r.into_string().unwrap_or_default();
                if code != 404 && code != 401 {
                    eprintln!("[rspc] query `{proc_name}` HTTP {code}: {body}");
                }
                return None;
            }
            Err(_) => return None,
        };
        let v: Value = resp.into_json().ok()?;
        if v.pointer("/result/type").and_then(|t| t.as_str()) == Some("response") {
            return v.pointer("/result/data").cloned().or(Some(Value::Null));
        }
        if attempt == 0 && is_unauthorized_rspc_error(&v) {
            if let Some(fresh) = force_refresh_access_token(Some(&token)) {
                token = fresh;
                continue;
            }
        }
        return None;
    }
    None
}

/// Execute an authenticated `rspc` POST mutation, returning `Ok(/result/data)` or `Err(server_message)`.
pub fn rspc_mutation_result(proc_name: &str, input: &Value) -> Result<Value, String> {
    // Allow read-only page-start (`workflow_start`) so automated E2E crawls can render
    // built-in pages (Schedule, Builder, Medals, Trophies, Keepsakes, Notifications),
    // while still blocking all real user-data mutations (chat, follows, store, settings, etc.).
    if SUPPRESS_LIVE_MUTATIONS.load(std::sync::atomic::Ordering::SeqCst)
        && proc_name != "workflow_start"
    {
        return Ok(Value::Null);
    }
    let api = api_base_url().ok_or_else(|| "Not connected to API".to_string())?;
    let url = format!("{api}/rspc/{proc_name}");
    let mut token = access_token().ok_or_else(|| "Not signed in".to_string())?;
    for attempt in 0..2 {
        let resp = match http_agent()
            .post(&url)
            .set("User-Agent", USER_AGENT)
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .send_json(input.clone())
        {
            Ok(r) => r,
            Err(ureq::Error::Status(401, _)) if attempt == 0 => {
                if let Some(fresh) = force_refresh_access_token(Some(&token)) {
                    token = fresh;
                    continue;
                }
                return Err("Session expired. Please sign in again.".into());
            }
            Err(ureq::Error::Status(code, r)) => {
                let body = r.into_string().unwrap_or_default();
                if let Ok(v) = serde_json::from_str::<Value>(&body) {
                    if let Some(msg) = v.pointer("/result/data/message").and_then(|m| m.as_str()) {
                        return Err(msg.to_string());
                    }
                }
                return Err(format!("Server returned HTTP {code}"));
            }
            Err(e) => return Err(format!("Network error: {e}")),
        };
        let v: Value = resp
            .into_json()
            .map_err(|_| "Invalid server response".to_string())?;
        if v.pointer("/result/type").and_then(|t| t.as_str()) == Some("response") {
            return Ok(v.pointer("/result/data").cloned().unwrap_or(Value::Null));
        }
        if attempt == 0 && is_unauthorized_rspc_error(&v) {
            if let Some(fresh) = force_refresh_access_token(Some(&token)) {
                token = fresh;
                continue;
            }
        }
        let msg = v
            .pointer("/result/data/message")
            .and_then(|m| m.as_str())
            .unwrap_or("Request failed")
            .to_string();
        return Err(msg);
    }
    Err("Request failed".into())
}

/// Execute an authenticated `rspc` POST mutation and return `/result/data` on success.
/// Automatically refreshes expired JWTs and retries once on HTTP 401 or rspc Unauthorized errors.
pub fn rspc_mutation(proc_name: &str, input: &Value) -> Option<Value> {
    match rspc_mutation_result(proc_name, input) {
        Ok(v) => Some(v),
        Err(e) => {
            eprintln!("[rspc] mutation `{proc_name}` failed: {e}");
            None
        }
    }
}

// ── Core Identity, Hubs & Channels ──

pub fn fetch_whoami() -> Option<Value> {
    rspc_query("auth_whoami", None)
}

pub fn fetch_niches() -> Option<Value> {
    rspc_query("niche_list", Some(&json!({ "first": 50 })))
}

pub fn fetch_categories(niche_id: &str) -> Option<Value> {
    rspc_query("category_list", Some(&json!({ "niche_id": niche_id })))
}

#[allow(dead_code)]
pub fn fetch_niche_memberships(niche_id: &str) -> Option<Value> {
    rspc_query(
        "niche_list_memberships",
        Some(&json!({
            "niche_id": niche_id,
            "search": null,
            "within_role_id": null,
            "not_within_role_id": null
        })),
    )
}

pub fn fetch_friend_groups() -> Option<Value> {
    rspc_query("friend_group_list", None)
}

pub fn create_friend_group(name: &str) -> Option<Value> {
    rspc_mutation("friend_group_create", &json!({ "name": name }))
}

pub fn save_userlist_filter(niche_id: &str, selected_group_ids: &[String]) {
    let _ = rspc_mutation(
        "friend_group_save_userlist_filter",
        &json!({ "niche_id": niche_id, "selected_group_ids": selected_group_ids }),
    );
}

pub fn fetch_presence(niche_id: &str) -> Option<Value> {
    rspc_query("presence_get", Some(&json!(niche_id)))
}

pub fn fetch_friend_group_presence(group_id: &str) -> Option<Value> {
    if group_id.is_empty() {
        return None;
    }
    rspc_query("friend_group_presence", Some(&json!(group_id)))
}

// ── Ticker, Store, Cosmetics, Trophies, Milestones & Dailies ──

pub fn fetch_ticker_list() -> Option<Value> {
    fetch_ticker_list_for_niche(None)
}

pub fn fetch_ticker_list_for_niche(niche_id: Option<&str>) -> Option<Value> {
    rspc_query("ticker_list", Some(&json!({ "niche_id": niche_id })))
}

pub fn set_ticker_source_on(bot_user_id: &str, niche_id: Option<&str>, kind: &str, on: bool) -> bool {
    rspc_mutation(
        "ticker_set_on",
        &json!({
            "bot_user_id": bot_user_id,
            "niche_id": niche_id,
            "kind": kind,
            "on": on,
        }),
    )
    .is_some()
}

pub fn fetch_store_wallet() -> Option<Value> {
    rspc_query("store_wallet", None)
}

pub fn fetch_store_products() -> Option<Value> {
    rspc_query("store_list_products", Some(&json!({})))
        .or_else(fetch_store_public_products)
}

pub fn fetch_store_public_products() -> Option<Value> {
    rspc_query("store_public_products", None)
}

pub fn fetch_store_purchases() -> Option<Value> {
    rspc_query("store_purchase_history", None)
}

pub fn mutate_store_purchase(product_id: &str) -> Option<Value> {
    rspc_mutation("store_purchase", &json!({ "product_id": product_id }))
}

pub fn fetch_cosmetics_catalog() -> Option<Value> {
    rspc_query("cosmetics_catalog", None)
}

#[allow(dead_code)]
pub fn fetch_cosmetics_mine() -> Option<Value> {
    rspc_query("cosmetics_mine", None)
}

#[allow(dead_code)]
pub fn equip_cosmetic(slot: &str, item_id: Option<&str>) -> Option<Value> {
    rspc_mutation(
        "cosmetics_equip",
        &json!({ "slot": slot, "item_id": item_id }),
    )
}

/// Batch-fetch equipped cosmetic loadouts (`apps/tawks/src/lib/cosmetics/api.ts`: `cosmetics_loadouts`).
pub fn fetch_cosmetics_loadouts(user_ids: &[String], hub_id: Option<&str>) -> Option<Value> {
    if user_ids.is_empty() {
        return None;
    }
    let mut payload = serde_json::Map::new();
    payload.insert("user_ids".into(), json!(user_ids));
    payload.insert("group_ids".into(), json!([]));
    if let Some(h) = hub_id.filter(|s| !s.is_empty()) {
        payload.insert("hub_id".into(), json!(h));
    }
    payload.insert("known".into(), json!({}));
    rspc_mutation("cosmetics_loadouts", &Value::Object(payload))
}

/// Merge a partial patch into the user's current live `ProfileCardLook` and save via
/// `profile_card_save` using the exact backend `ProfileCardLook` schema (`libs/services/store/profile_card.rs`).
pub fn save_profile_card_merged(
    user_id: &str,
    patch: impl FnOnce(&mut serde_json::Map<String, Value>),
) -> Result<Value, String> {
    let existing = fetch_profile_card(user_id).unwrap_or_else(|| json!({}));
    let mut obj = serde_json::Map::new();
    let get = |k: &str| existing.get(k).cloned();
    obj.insert(
        "layout".into(),
        get("layout")
            .filter(|v| v.as_str().is_some_and(|s| s == "compact" || s == "header"))
            .unwrap_or_else(|| json!("compact")),
    );
    let existing_accent = get("accent").filter(|v| {
        v.as_str().is_some_and(|s| s.starts_with('#') && s.len() == 7)
            || v.get("stops").and_then(|s| s.as_array()).is_some()
    });
    obj.insert(
        "accent".into(),
        existing_accent.unwrap_or_else(|| json!("#22c55e")),
    );
    obj.insert(
        "base".into(),
        get("base")
            .filter(|v| matches!(v.as_str(), Some("wash" | "gradient" | "banner")))
            .unwrap_or_else(|| json!("wash")),
    );
    for arr_k in ["backdrop", "frame", "name"] {
        obj.insert(
            arr_k.into(),
            get(arr_k)
                .filter(|v| v.is_array())
                .unwrap_or_else(|| json!([])),
        );
    }
    obj.insert(
        "widgets".into(),
        get("widgets")
            .filter(|v| v.is_array())
            .unwrap_or_else(|| json!(["playing", "milestone", "streak", "team"])),
    );
    obj.insert(
        "tagline".into(),
        get("tagline")
            .filter(|v| v.is_string())
            .unwrap_or_else(|| json!("")),
    );
    for opt_k in ["stand", "pose", "trophy", "rarity_frame", "name_colour", "stand_colour", "effect_colour"] {
        if let Some(v) = get(opt_k).filter(|v| !v.is_null()) {
            obj.insert(opt_k.into(), v);
        }
    }
    patch(&mut obj);
    // Ensure all layer `intensity` values are integers (`i32`) as required by backend `CardLayer`.
    for arr_k in ["backdrop", "frame", "name"] {
        if let Some(list) = obj.get_mut(arr_k).and_then(|v| v.as_array_mut()) {
            for item in list.iter_mut() {
                if let Some(m) = item.as_object_mut() {
                    if let Some(f) = m.get("intensity").and_then(|v| v.as_f64()) {
                        m.insert("intensity".into(), json!(f.round().clamp(0.0, 100.0) as i32));
                    }
                    for nk in ["color", "blend", "origin"] {
                        if m.get(nk).is_some_and(|v| v.is_null()) {
                            m.remove(nk);
                        }
                    }
                }
            }
        }
    }
    save_profile_card(&Value::Object(obj))
}

pub fn fetch_trophy_catalog() -> Option<Value> {
    rspc_query("trophy_catalog", None)
}

#[allow(dead_code)]
pub fn fetch_trophy_mine() -> Option<Value> {
    rspc_query("trophy_mine", None)
}

pub fn fetch_milestone_list() -> Option<Value> {
    rspc_query(
        "milestone_list",
        Some(&json!({ "scope": null, "game_id": null })),
    )
}

#[allow(dead_code)]
pub fn fetch_milestone_progress_user() -> Option<Value> {
    rspc_query("milestone_progress_user", None)
}

pub fn fetch_dailies_today() -> Option<Value> {
    rspc_query("dailies_today", None)
}

// ── Arcade Games (`Skyline`, `Drift`, `Gale`, `Lantern`, `Observatory`, `Foundry`) ──

pub fn fetch_arcade_today(game: &str) -> Option<Value> {
    rspc_query("arcade_today", Some(&json!(game)))
}

pub fn fetch_arcade_board(game: &str) -> Option<Value> {
    fetch_arcade_board_with(game, None, None)
}

pub fn fetch_arcade_board_with(game: &str, day: Option<&str>, order: Option<&str>) -> Option<Value> {
    rspc_query(
        "arcade_board",
        Some(&json!({ "game": game, "day": day, "order": order })),
    )
}

pub fn fetch_arcade_ghosts(game: &str) -> Option<Value> {
    rspc_query("arcade_ghosts", Some(&json!(game)))
}

pub fn submit_arcade_play(game: &str, day: &str, play: Value) -> Option<Value> {
    rspc_mutation(
        "arcade_submit",
        &json!({ "game": game, "day": day, "play": play }),
    )
}

#[allow(dead_code)]
pub fn submit_arcade_score(game: &str, score: i64) -> Option<Value> {
    let day = fetch_arcade_today(game)
        .and_then(|v| v.get("day").and_then(|d| d.as_str()).map(str::to_string))
        .unwrap_or_default();
    rspc_mutation(
        "arcade_submit",
        &json!({ "game": game, "day": day, "play": { "score": score } }),
    )
}

// ── Chat, Reactions, Notifications & Search ──

pub fn fetch_chat_messages(chat_id: &str, last: i32) -> Option<Value> {
    fetch_chat_messages_before(chat_id, last, None)
}

pub fn fetch_chat_messages_before(chat_id: &str, last: i32, before: Option<&str>) -> Option<Value> {
    rspc_query(
        "chat_messages",
        Some(&json!({ "chat_id": chat_id, "last": last, "before": before })),
    )
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UploadedAttachment {
    pub id: String,
    pub filename: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub content_type: String,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
}

/// Build an RFC 7578 `multipart/form-data` payload for `/upload-attachment`.
pub fn build_attachment_multipart(
    boundary: &str,
    channel_id: &str,
    filename: &str,
    content_type: &str,
    bytes: &[u8],
) -> Vec<u8> {
    let safe_name = filename.replace(['"', '\r', '\n'], "_");
    let safe_mime = if content_type.trim().is_empty() {
        "application/octet-stream"
    } else {
        content_type.trim()
    };
    let mut body = Vec::with_capacity(bytes.len() + 512);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"channel_id\"\r\n\r\n");
    body.extend_from_slice(channel_id.as_bytes());
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{safe_name}\"\r\nContent-Type: {safe_mime}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// Upload a chat attachment via `POST {api}/upload-attachment` (multipart/form-data) or
/// S3 multipart direct upload for files > 90 MB. Matches `apps/tawks/src/lib/attachment-upload.ts`.
pub fn upload_chat_attachment(
    channel_id: &str,
    filename: &str,
    content_type: &str,
    bytes: &[u8],
) -> Result<UploadedAttachment, String> {
    if bytes.is_empty() {
        return Err("File is empty".into());
    }
    if channel_id.trim().is_empty() {
        return Err("No active chat channel".into());
    }
    let api = api_base_url().ok_or_else(|| "No API URL configured".to_string())?;
    let direct_threshold = 90 * 1024 * 1024usize;

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .build();

    if bytes.len() > direct_threshold {
        return upload_chat_attachment_direct(&agent, &api, channel_id, filename, content_type, bytes);
    }

    let boundary = format!(
        "----FormaTawksBoundary{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1)
    );
    let payload = build_attachment_multipart(&boundary, channel_id, filename, content_type, bytes);
    let url = format!("{api}/upload-attachment");

    for attempt in 0..2 {
        let token = access_token().ok_or_else(|| "Sign in to upload files".to_string())?;
        let resp = agent
            .post(&url)
            .set("User-Agent", USER_AGENT)
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
            .send_bytes(&payload);
        match resp {
            Ok(r) => {
                let text = r.into_string().map_err(|e| format!("Invalid upload response: {e}"))?;
                let parsed: UploadedAttachment = serde_json::from_str(&text)
                    .map_err(|e| format!("Could not parse attachment response: {e}"))?;
                return Ok(parsed);
            }
            Err(ureq::Error::Status(401, _)) if attempt == 0 => {
                let _ = force_refresh_access_token(Some(&token));
            }
            Err(ureq::Error::Status(code, r)) => {
                let err_msg = r
                    .into_json::<Value>()
                    .ok()
                    .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(|s| s.to_string()))
                    .unwrap_or_else(|| format!("Upload failed (HTTP {code})"));
                return Err(err_msg);
            }
            Err(e) => return Err(format!("Upload failed: {e}")),
        }
    }
    Err("Upload failed after token refresh".into())
}

fn upload_chat_attachment_direct(
    agent: &ureq::Agent,
    api: &str,
    channel_id: &str,
    filename: &str,
    content_type: &str,
    bytes: &[u8],
) -> Result<UploadedAttachment, String> {
    let token = access_token().ok_or_else(|| "Sign in to upload files".to_string())?;
    let start_resp = agent
        .post(&format!("{api}/upload-attachment/start"))
        .set("User-Agent", USER_AGENT)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json")
        .send_json(json!({
            "channel_id": channel_id,
            "filename": filename,
            "content_type": if content_type.is_empty() { Value::Null } else { json!(content_type) },
            "size": bytes.len(),
        }))
        .map_err(|e| format!("Could not start large upload: {e}"))?;
    let started: Value = start_resp
        .into_json()
        .map_err(|e| format!("Invalid direct upload start response: {e}"))?;
    let key = started.get("key").and_then(Value::as_str).unwrap_or("").to_string();
    let upload_id = started.get("upload_id").and_then(Value::as_str).unwrap_or("").to_string();
    let part_size = started.get("part_size").and_then(Value::as_u64).unwrap_or(10 * 1024 * 1024) as usize;
    let parts = started
        .get("parts")
        .and_then(Value::as_array)
        .ok_or_else(|| "Missing upload parts".to_string())?;

    let mut etags = Vec::with_capacity(parts.len());
    for part in parts {
        let part_num = part.get("part_number").and_then(Value::as_u64).unwrap_or(1) as usize;
        let part_url = part.get("url").and_then(Value::as_str).unwrap_or("");
        let start = (part_num.saturating_sub(1)) * part_size;
        let end = (start + part_size).min(bytes.len());
        let slice = &bytes[start..end];
        let put_res = agent.put(part_url).send_bytes(slice);
        let etag = match put_res {
            Ok(r) => r.header("ETag").or_else(|| r.header("etag")).unwrap_or("").to_string(),
            Err(e) => {
                let _ = agent
                    .post(&format!("{api}/upload-attachment/abort"))
                    .set("User-Agent", USER_AGENT)
                    .set("Authorization", &format!("Bearer {token}"))
                    .set("Content-Type", "application/json")
                    .send_json(json!({ "key": key, "upload_id": upload_id }));
                return Err(format!("Upload interrupted on part {part_num}: {e}"));
            }
        };
        etags.push(json!({ "part_number": part_num, "etag": etag }));
    }

    let done_resp = agent
        .post(&format!("{api}/upload-attachment/complete"))
        .set("User-Agent", USER_AGENT)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json")
        .send_json(json!({
            "key": key,
            "upload_id": upload_id,
            "filename": filename,
            "parts": etags,
        }))
        .map_err(|e| format!("Could not finish large upload: {e}"))?;
    let text = done_resp
        .into_string()
        .map_err(|e| format!("Invalid direct upload completion response: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("Could not parse uploaded attachment: {e}"))
}

pub fn send_chat_message(chat_id: &str, text: &str) -> Option<Value> {
    send_chat_message_with_attachments(chat_id, text, &[])
}

pub fn send_chat_message_with_attachments(
    chat_id: &str,
    text: &str,
    attachment_ids: &[String],
) -> Option<Value> {
    let atts = if attachment_ids.is_empty() {
        Value::Null
    } else {
        json!(attachment_ids)
    };
    rspc_mutation(
        "chat_create_message",
        &json!({
            "chat_id": chat_id,
            "contents": {
                "text": text,
                "attachments": atts
            }
        }),
    )
}

pub fn send_thread_reply(
    chat_id: &str,
    parent_message_id: &str,
    text: &str,
    also_in_channel: bool,
) -> Option<Value> {
    send_thread_reply_with_attachments(chat_id, parent_message_id, text, also_in_channel, &[])
}

pub fn send_thread_reply_with_attachments(
    _chat_id: &str,
    parent_message_id: &str,
    text: &str,
    also_in_channel: bool,
    attachment_ids: &[String],
) -> Option<Value> {
    let atts = if attachment_ids.is_empty() {
        Value::Null
    } else {
        json!(attachment_ids)
    };
    rspc_mutation(
        "thread_create_reply",
        &json!({
            "parent_message_id": parent_message_id,
            "also_in_channel": also_in_channel,
            "contents": {
                "text": text,
                "attachments": atts
            }
        }),
    )
}

pub fn fetch_thread_replies(parent_message_id: &str) -> Option<Value> {
    if parent_message_id.is_empty() {
        return None;
    }
    rspc_query(
        "thread_list_replies",
        Some(&json!({ "parent_message_id": parent_message_id })),
    )
}

pub fn edit_chat_message(message_id: &str, content: &str) -> Option<Value> {
    rspc_mutation(
        "chat_edit_message",
        &json!({ "message_id": message_id, "content": content }),
    )
}

pub fn delete_chat_message(message_id: &str) -> Option<Value> {
    rspc_mutation("chat_delete_message", &json!(message_id))
}

#[allow(dead_code)]
pub fn search_chat(chat_id: &str, query: &str) -> Option<Value> {
    rspc_query(
        "chat_search",
        Some(&json!({ "chat_id": chat_id, "query": query })),
    )
}

pub fn send_chat_typing(chat_id: &str) {
    let _ = rspc_mutation("chat_typing", &json!(chat_id));
}

pub fn toggle_reaction(message_id: &str, emoji: &str) -> Option<Value> {
    rspc_mutation(
        "reaction_toggle",
        &json!({ "message_id": message_id, "emoji": emoji }),
    )
}

pub fn fetch_reactions_for_messages(message_ids: &[String]) -> Option<Value> {
    if message_ids.is_empty() {
        return None;
    }
    rspc_query("reaction_list_for_messages", Some(&json!(message_ids)))
}

pub fn fetch_notifications() -> Option<Value> {
    rspc_query("notifications_list", Some(&json!(30)))
}

pub fn mark_all_notifications_read() {
    let _ = rspc_mutation("notifications_clear_all", &Value::Null);
}

pub fn fetch_sidebar_layout() -> Option<Value> {
    if is_guest_session() {
        return None;
    }
    rspc_query("account_sidebar_layout", None)
}

pub fn patch_sidebar_layout(patch: &Value) -> bool {
    if is_guest_session() {
        return false;
    }
    rspc_mutation("account_sidebar_layout_patch", patch).is_some()
}

// ── Live Settings Queries & Mutations ──

pub fn fetch_privacy_presence_alerts() -> String {
    rspc_query("privacy_presence_alerts", None)
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "friends".into())
}

pub fn set_privacy_presence_alerts(mode: &str) -> bool {
    rspc_mutation("privacy_set_presence_alerts", &json!(mode)).is_some()
}

/// Fetches account-level "Show friends what I'm playing" (`presence_sharing`) -> `(share, chosen)`.
pub fn fetch_presence_sharing() -> Option<(bool, bool)> {
    let val = rspc_query("presence_sharing", None)?;
    let share = val.get("share").and_then(|v| v.as_bool())?;
    let chosen = val.get("chosen").and_then(|v| v.as_bool()).unwrap_or(false);
    Some((share, chosen))
}

/// Updates account-level "Show friends what I'm playing" (`presence_set_sharing`).
pub fn set_presence_sharing(share: bool) -> bool {
    rspc_mutation("presence_set_sharing", &json!(share)).is_some()
}

/// Fetches the latest detectable PC games list if newer than `version` (`presence_detectable_games`).
pub fn fetch_detectable_games(version: Option<&str>) -> Option<Value> {
    let mut input = serde_json::Map::new();
    if let Some(v) = version {
        if !v.is_empty() {
            input.insert("version".into(), json!(v));
        }
    }
    rspc_query("presence_detectable_games", Some(&Value::Object(input)))
}

/// Recursively drops JSON object fields whose value is `null`, matching Tauri's `activityInput()`.
pub fn strip_json_nulls(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                if !v.is_null() {
                    out.insert(k.clone(), strip_json_nulls(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(strip_json_nulls).collect()),
        other => other.clone(),
    }
}

/// Reports the currently running PC game and/or rich activity to the Tawks backend (`presence_set_game`).
pub fn report_presence_game(game_id: Option<&str>, activity: Option<&Value>) -> bool {
    let mut input = serde_json::Map::new();
    if let Some(id) = game_id {
        if !id.is_empty() {
            input.insert("game_id".into(), json!(id));
        }
    }
    if let Some(act) = activity {
        input.insert("activity".into(), strip_json_nulls(act));
    }
    rspc_mutation("presence_set_game", &Value::Object(input)).is_some()
}

/// Reports a finished offline game/season captured via rich presence (`presence_offline_result`).
pub fn report_presence_offline_result(report: &Value) -> bool {
    rspc_mutation("presence_offline_result", &strip_json_nulls(report)).is_some()
}

pub fn fetch_nicknames_allowed() -> bool {
    rspc_query("nicknames_allowed", None)
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

pub fn set_nicknames_allowed(on: bool) -> bool {
    rspc_mutation("nicknames_set_allowed", &json!(on)).is_some()
}

pub fn fetch_play_tracking() -> bool {
    rspc_query("privacy_play_tracking", None)
        .and_then(|v| v.get("on").and_then(|b| b.as_bool()))
        .unwrap_or(true)
}

pub fn set_play_tracking(on: bool) -> bool {
    rspc_mutation("privacy_set_play_tracking", &json!(on)).is_some()
}

pub fn delete_play_history() -> bool {
    rspc_mutation("privacy_delete_play_history", &json!(null)).is_some()
}

pub fn create_device_link_code() -> Option<String> {
    rspc_mutation("auth_device_link_create", &Value::Null)
        .and_then(|v| v.get("code").and_then(|c| c.as_str()).map(str::to_string))
}

pub fn fetch_my_bots_list() -> Vec<(String, String)> {
    rspc_query("bot_list_mine", None)
        .and_then(|v| {
            v.get("bots")
                .and_then(|b| b.as_array())
                .or_else(|| v.as_array())
                .cloned()
        })
        .map(|arr| {
            arr.into_iter()
                .map(|b| {
                    let name = b
                        .get("display_name")
                        .or_else(|| b.get("username"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Bot")
                        .to_string();
                    let id = b
                        .get("user_id")
                        .or_else(|| b.get("id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    (name, id)
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn fetch_site_permissions() -> Vec<String> {
    rspc_query("site_permissions_mine", None)
        .and_then(|v| v.as_array().cloned())
        .map(|arr| {
            arr.into_iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

// ── Schedule, Requests, Builder, Profile & Lobbies ──

#[allow(dead_code)]
pub fn fetch_schedule_tonight() -> Option<Value> {
    rspc_query("schedule_tonight", None)
        .or_else(|| rspc_query("schedule_list", Some(&json!({ "from": null, "to": null }))))
}

pub fn fetch_requests_list() -> Option<Value> {
    rspc_query("requests_list", None)
}

pub fn fetch_my_bots() -> Option<Value> {
    rspc_query("bot_list_mine", None)
}

/// Returns `true` iff the signed-in user has at least one hub in the Builder
/// (matching `apps/tawks/src/lib/hub-builder.svelte.ts` `builderHubs.list.length > 0`).
pub fn has_builder_hubs() -> bool {
    if is_guest_session() || !is_live_api() {
        return false;
    }
    rspc_query("hub_builder_hubs", None)
        .and_then(|v| v.as_array().map(|a| !a.is_empty()))
        .unwrap_or(false)
}

#[allow(dead_code)]
pub fn fetch_workflow_definitions() -> Option<Value> {
    rspc_query("workflow_list_definitions", None)
}

pub fn fetch_profile_card(user_id: &str) -> Option<Value> {
    rspc_query("profile_card_of", Some(&json!(user_id)))
}

pub fn fetch_profile_get(user_id: &str) -> Option<Value> {
    rspc_query("profile_get", Some(&json!({ "user_id": user_id })))
}

pub fn fetch_milestone_showcase(user_id: &str) -> Option<Value> {
    rspc_query("milestone_showcase", Some(&json!(user_id)))
}

pub fn fetch_pin_list(chat_id: &str) -> Option<Value> {
    if chat_id.is_empty() {
        return None;
    }
    rspc_query("pin_list", Some(&json!(chat_id)))
}

pub fn toggle_pin(message_id: &str) -> Result<Value, String> {
    rspc_mutation_result("pin_toggle", &json!({ "message_id": message_id }))
}

pub fn fetch_thread_counts_batch(message_ids: &[String]) -> Option<Value> {
    if message_ids.is_empty() {
        return None;
    }
    rspc_query(
        "thread_get_counts_batch",
        Some(&json!({ "message_ids": message_ids })),
    )
}

pub fn open_direct_dm(user_id: &str) -> Option<Value> {
    if user_id.is_empty() {
        return None;
    }
    rspc_mutation("friend_group_direct", &json!({ "user_id": user_id }))
}

pub fn fetch_effects_mine() -> Option<Value> {
    rspc_query("effects_mine", None)
}

pub fn fetch_effects_of(user_id: &str) -> Option<Value> {
    rspc_query("effects_of", Some(&json!(user_id)))
}

pub fn fetch_party_costume_of(user_id: &str) -> Option<Value> {
    rspc_query("party_costume_of", Some(&json!(user_id)))
}

pub fn wear_effect(effect_id: Option<&str>) -> Result<Value, String> {
    wear_effect_kind("card", effect_id)
}

pub fn wear_effect_kind(kind: &str, effect_id: Option<&str>) -> Result<Value, String> {
    let cleaned = effect_id.map(|s| s.strip_prefix("effect-").unwrap_or(s));
    rspc_mutation_result(
        "effects_wear",
        &json!({ "kind": kind, "effect_id": cleaned }),
    )
}

pub fn fetch_party_wardrobe() -> Option<Value> {
    rspc_query("party_wardrobe", None)
}

pub fn apply_party_costume_full(costume: &Value) -> Result<Value, String> {
    rspc_mutation_result("party_costume_apply", &json!({ "costume": normalize_costume_input(costume) }))
}

/// Match `apps/tawks/src/lib/costume-input.ts`:
/// ensure required collections (`extras`, `reaction_pool`, `tints`) exist.
fn normalize_costume_input(raw: &Value) -> Value {
    let mut out = serde_json::Map::new();
    let color = raw
        .get("color")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("clover");
    out.insert("color".into(), json!(color));
    for k in ["body_width", "head", "hat", "shirt", "pants", "shoes", "gloves", "bag", "model_id", "reaction"] {
        if let Some(v) = raw.get(k) {
            if !v.is_null() {
                out.insert(k.into(), v.clone());
            }
        }
    }
    let extras = raw
        .get("extras")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    out.insert("extras".into(), Value::Array(extras));
    out.insert(
        "shuffle_reactions".into(),
        json!(raw.get("shuffle_reactions").and_then(|v| v.as_bool()).unwrap_or(false)),
    );
    out.insert("reaction_pool".into(), json!([]));
    out.insert(
        "tints".into(),
        raw.get("tints").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({})),
    );
    Value::Object(out)
}

pub fn apply_party_color(color: &str) -> Result<Value, String> {
    let mut costume = fetch_party_wardrobe()
        .and_then(|w| w.get("costume").cloned())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({ "color": color }));
    if let Some(obj) = costume.as_object_mut() {
        obj.insert("color".into(), json!(color));
    }
    apply_party_costume_full(&costume)
}

pub fn apply_party_costume(item_id: &str) -> Result<Value, String> {
    let bare = item_id.strip_prefix("tawkathon-").unwrap_or(item_id);
    let lower = bare.to_ascii_lowercase();
    let mut costume = fetch_party_wardrobe()
        .and_then(|w| w.get("costume").cloned())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({ "color": "clover" }));
    if let Some(obj) = costume.as_object_mut() {
        if lower.starts_with("reaction-") {
            let same = obj.get("reaction").and_then(|v| v.as_str()) == Some(bare);
            if same {
                obj.remove("reaction");
            } else {
                obj.insert("reaction".into(), json!(bare));
            }
        } else if lower.starts_with("model-") {
            let same = obj.get("model_id").and_then(|v| v.as_str()) == Some(bare);
            if same {
                obj.remove("model_id");
            } else {
                obj.insert("model_id".into(), json!(bare));
            }
        } else if lower.starts_with("extra-") {
            let mut list: Vec<Value> = obj
                .get("extras")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if let Some(pos) = list.iter().position(|v| v.as_str() == Some(bare)) {
                list.remove(pos);
            } else {
                list.push(json!(bare));
            }
            obj.insert("extras".into(), Value::Array(list));
        } else {
            let slot = if lower.starts_with("hat-") || lower.contains("hat") || lower.contains("helm") || lower.contains("crown") || lower.contains("cap") {
                "hat"
            } else if lower.starts_with("shirt-") || lower.contains("shirt") || lower.contains("jersey") || lower.contains("hoodie") || lower.contains("coat") {
                "shirt"
            } else if lower.starts_with("pants-") || lower.contains("pants") || lower.contains("shorts") {
                "pants"
            } else if lower.starts_with("shoes-") || lower.contains("shoe") || lower.contains("boot") || lower.contains("skate") {
                "shoes"
            } else if lower.starts_with("gloves-") || lower.contains("glove") || lower.contains("mitt") {
                "gloves"
            } else if lower.starts_with("bag-") || lower.contains("bag") || lower.contains("pack") || lower.contains("cape") || lower.contains("wings") {
                "bag"
            } else {
                "head"
            };
            let same = obj.get(slot).and_then(|v| v.as_str()) == Some(bare);
            if same {
                obj.remove(slot);
            } else {
                obj.insert(slot.to_string(), json!(bare));
            }
        }
    }
    apply_party_costume_full(&costume)
}

pub fn mutate_store_purchase_checked(
    product_id: &str,
    expected_price: Option<i64>,
) -> Result<Value, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let req_id = format!("forma-{}-{now}", std::process::id());
    rspc_mutation_result(
        "store_purchase",
        &json!({
            "product_id": product_id,
            "request_id": req_id,
            "expected_price": expected_price,
        }),
    )
}

pub fn submit_arcade_play_result(game: &str, day: &str, play: Value) -> Result<Value, String> {
    rspc_mutation_result(
        "arcade_submit",
        &json!({ "game": game, "day": day, "play": play }),
    )
}

pub fn submit_feedback_request(kind: &str, text: &str) -> Result<Value, String> {
    let api = api_base_url().ok_or_else(|| "Not connected to API".to_string())?;
    let token = access_token().ok_or_else(|| "Sign in to submit requests.".to_string())?;
    let valid_kind = match kind.trim().to_ascii_lowercase().as_str() {
        "bug" => "bug",
        "improvement" | "improve" => "improvement",
        _ => "feature",
    };
    let origin_json = json!({
        "url": format!("{PROD_WEB_URL}/requests"),
        "niche": null,
        "channel": null,
        "platform": "forma-desktop",
        "os": std::env::consts::OS,
        "version": env!("CARGO_PKG_VERSION"),
        "build": "forma",
        "user_agent": USER_AGENT,
    })
    .to_string();
    let boundary = format!(
        "----FormaBoundary{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let body = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"kind\"\r\n\r\n{valid_kind}\r\n\
         --{b}\r\nContent-Disposition: form-data; name=\"text\"\r\n\r\n{text}\r\n\
         --{b}\r\nContent-Disposition: form-data; name=\"origin\"\r\n\r\n{origin_json}\r\n\
         --{b}\r\nContent-Disposition: form-data; name=\"board\"\r\n\r\ntrue\r\n\
         --{b}--\r\n",
        b = boundary
    );
    let url = format!("{api}/feedback");
    let resp = http_agent()
        .post(&url)
        .set("User-Agent", USER_AGENT)
        .set("Authorization", &format!("Bearer {token}"))
        .set(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send_string(&body)
        .map_err(|e| format!("Failed to submit request: {e}"))?;
    Ok(resp.into_json().unwrap_or(Value::Null))
}

pub fn fetch_social_birthday() -> Option<Value> {
    rspc_query("social_birthday", None)
}

pub fn save_social_birthday(month: u32, day: u32) -> Result<Value, String> {
    save_social_birthday_full(Some((month, day)), true)
}

pub fn save_social_birthday_full(birthday: Option<(u32, u32)>, shown: bool) -> Result<Value, String> {
    let bday_val = birthday.map(|(m, d)| json!({ "month": m, "day": d }));
    rspc_mutation_result(
        "social_birthday_save",
        &json!({ "birthday": bday_val, "shown": shown }),
    )
}

pub fn fetch_passkeys() -> Option<Value> {
    rspc_query("passkey_list", None)
}

pub fn revoke_passkey(passkey_id: &str) -> Result<Value, String> {
    rspc_mutation_result("passkey_revoke", &json!(passkey_id))
}

pub fn export_account_data() -> Result<Value, String> {
    rspc_mutation_result("account_export", &Value::Null)
}

pub fn delete_account(username: &str) -> Result<Value, String> {
    rspc_mutation_result("account_delete", &json!({ "username": username }))
}

pub fn fetch_ticker_leagues() -> Option<Value> {
    fetch_ticker_leagues_for_niche(None)
}

pub fn fetch_ticker_leagues_for_niche(niche_id: Option<&str>) -> Option<Value> {
    rspc_query("ticker_leagues", Some(&json!({ "niche_id": niche_id })))
}

pub fn save_ticker_leagues(leagues: &[String]) -> Result<Value, String> {
    rspc_mutation_result("ticker_set_leagues", &json!({ "leagues": leagues }))
}

pub fn fetch_cosmetics_view_settings() -> Option<Value> {
    rspc_query("cosmetics_view_settings", None)
}

pub fn save_cosmetics_view_settings(
    level: &str,
    chat_motion: bool,
    lobby_motion: bool,
    sounds: bool,
) -> Result<Value, String> {
    rspc_mutation_result(
        "cosmetics_view_settings_save",
        &json!({
            "level": level,
            "chat_motion": chat_motion,
            "lobby_motion": lobby_motion,
            "sounds": sounds,
        }),
    )
}

pub fn niche_leave(niche_id: &str) -> Result<Value, String> {
    rspc_mutation_result("niche_leave", &json!(niche_id))
}

pub fn mark_notification_read(id: &str) -> Option<Value> {
    rspc_mutation("notifications_mark_read", &json!({ "ids": [id] }))
}

pub fn clear_notifications(keys: &[String]) -> Option<Value> {
    rspc_mutation("notifications_clear", &json!({ "keys": keys }))
}

pub fn fetch_notifications_unread_count() -> u64 {
    rspc_query("notifications_unread_count", None)
        .and_then(|v| v.as_u64().or_else(|| v.get("count").and_then(|c| c.as_u64())))
        .unwrap_or(0)
}

pub fn set_my_status(text: Option<&str>) -> Option<Value> {
    set_my_status_with_expiry(text, None)
}

pub fn set_my_status_with_expiry(text: Option<&str>, expires_in: Option<&str>) -> Option<Value> {
    rspc_mutation(
        "profile_set_status",
        &json!({ "text": text, "expires_in": expires_in }),
    )
}

// ── Local Persisted Device Preferences (Ticker, Notifications, Desktop, Overlay) ──

fn prefs_path() -> PathBuf {
    if let Ok(dir) = std::env::var("FORMA_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir).join("prefs.json");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".config/forma-tawks/prefs.json");
        }
    }
    std::env::temp_dir().join("forma-tawks/prefs.json")
}

pub fn load_local_prefs() -> Value {
    if std::env::var("FORMA_PARITY_PORT")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        return json!({});
    }
    std::fs::read_to_string(prefs_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}))
}

pub fn save_local_pref(key: &str, val: Value) {
    if std::env::var("FORMA_PARITY_PORT")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        return;
    }
    let mut prefs = load_local_prefs();
    if let Some(obj) = prefs.as_object_mut() {
        obj.insert(key.to_string(), val);
    }
    let path = prefs_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(s) = serde_json::to_string_pretty(&prefs) {
        let _ = std::fs::write(path, s);
    }
}

pub fn get_local_pref_bool(key: &str, default: bool) -> bool {
    load_local_prefs()
        .get(key)
        .and_then(|v| v.as_bool())
        .unwrap_or(default)
}

pub fn get_local_pref_str(key: &str, default: &str) -> String {
    load_local_prefs()
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| default.to_string())
}

pub fn get_local_pref_f32(key: &str, default: f32) -> f32 {
    load_local_prefs()
        .get(key)
        .and_then(|v| v.as_f64())
        .map(|f| f as f32)
        .unwrap_or(default)
}

pub fn set_ticker_enabled(on: bool) {
    save_local_pref("ticker_enabled", json!(on));
}

pub fn is_ticker_enabled() -> bool {
    get_local_pref_bool("ticker_enabled", true)
}

// ── Store Gifts, Ticket Shop, Billboard & Lobby Intro ──

pub fn fetch_store_gifts() -> Option<Value> {
    rspc_query("store_gifts", None)
}

pub fn fetch_store_gift_friends(product_id: &str) -> Option<Value> {
    rspc_query("store_gift_friends", Some(&json!(product_id)))
}

pub fn send_store_gift(
    product_id: &str,
    recipient_id: &str,
    note: Option<&str>,
    expected_price: Option<i64>,
) -> Result<Value, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let req_id = format!("forma-gift-{}-{now}", std::process::id());
    rspc_mutation_result(
        "store_gift_send",
        &json!({
            "product_id": product_id,
            "recipient_id": recipient_id,
            "note": note,
            "request_id": req_id,
            "expected_price": expected_price,
        }),
    )
}

pub fn decline_store_gift(gift_id: &str) -> Result<Value, String> {
    rspc_mutation_result("store_gift_decline", &json!(gift_id))
}

pub fn fetch_ticket_shop() -> Option<Value> {
    rspc_query("store_ticket_shop", None)
}

pub fn start_ticket_checkout(tickets: i64) -> Result<Value, String> {
    rspc_mutation_result("store_ticket_checkout", &json!({ "tickets": tickets }))
}

pub fn fetch_billboard_shop() -> Option<Value> {
    rspc_query("billboard_shop", None)
}

pub fn fetch_lobby_intro_mine() -> Option<Value> {
    rspc_query("lobby_intro_mine", None)
}

pub fn buy_lobby_intro(expected_price: i64) -> Result<Value, String> {
    rspc_mutation_result("lobby_intro_buy", &json!({ "expected_price": expected_price }))
}

pub fn save_profile_card(card: &Value) -> Result<Value, String> {
    rspc_mutation_result("profile_card_save", card)
}

pub fn update_profile(
    display_name: Option<&str>,
    bio: Option<&str>,
    remove_banner: Option<bool>,
) -> Result<Value, String> {
    rspc_mutation_result(
        "profile_update",
        &json!({
            "display_name": display_name,
            "bio": bio,
            "remove_banner": remove_banner,
        }),
    )
}

// ── Medals Showcase, Trophies & Keepsakes ──

pub fn fetch_milestone_showcase_pins() -> Option<Value> {
    rspc_query("milestone_showcase_pins", None)
}

pub fn set_milestone_showcase_pin(progress_id: &str, position: i32) -> Result<Value, String> {
    rspc_mutation_result(
        "milestone_showcase_set",
        &json!({ "milestone_progress_id": progress_id, "position": position }),
    )
}

pub fn feature_milestone_showcase(progress_id: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "milestone_showcase_feature",
        &json!({ "milestone_progress_id": progress_id }),
    )
}

pub fn remove_milestone_showcase_pin(position: i32) -> Result<Value, String> {
    rspc_mutation_result("milestone_showcase_remove", &json!({ "position": position }))
}

pub fn fetch_milestone_holders(milestone_key: &str) -> Option<Value> {
    rspc_query("milestone_holders", Some(&json!(milestone_key)))
}

pub fn mint_trophy(
    design: &Value,
    name: &str,
    line: Option<&str>,
    expected_price: Option<i64>,
) -> Result<Value, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let req_id = format!("forma-trophy-{}-{now}", std::process::id());
    rspc_mutation_result(
        "trophy_mint",
        &json!({
            "design": design,
            "name": name,
            "line": line,
            "expected_price": expected_price,
            "request_id": req_id,
        }),
    )
}

pub fn fetch_trophy_detail(trophy_id: &str) -> Option<Value> {
    rspc_query("trophy_detail", Some(&json!(trophy_id)))
}

pub fn set_trophy_hidden(trophy_id: &str, hidden: bool) -> Result<Value, String> {
    rspc_mutation_result(
        "trophy_set_hidden",
        &json!({ "trophy_id": trophy_id, "hidden": hidden }),
    )
}

pub fn fetch_keepsakes_mine() -> Option<Value> {
    rspc_query("keepsakes_mine", None)
}

pub fn fetch_keepsake_get(id: &str) -> Option<Value> {
    rspc_query("keepsakes_get", Some(&json!(id)))
}

pub fn fetch_keepsakes_sources(kind: &str, within: Option<&str>) -> Option<Value> {
    rspc_query("keepsakes_sources", Some(&json!({ "kind": kind, "within": within })))
}

pub fn fetch_keepsakes_draft(kind: &str, source: &str) -> Option<Value> {
    rspc_query("keepsakes_draft", Some(&json!({ "kind": kind, "source": source })))
}

pub fn make_keepsake(
    kind: &str,
    source: &str,
    design: &str,
    expected_price: i64,
) -> Result<Value, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let req_id = format!("forma-ks-{}-{now}", std::process::id());
    rspc_mutation_result(
        "keepsakes_make",
        &json!({
            "kind": kind,
            "source": source,
            "design": design,
            "expected_price": expected_price,
            "request_id": req_id,
        }),
    )
}

pub fn restyle_keepsake(id: &str, design: &str, expected_price: i64) -> Result<Value, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let req_id = format!("forma-ksr-{}-{now}", std::process::id());
    rspc_mutation_result(
        "keepsakes_restyle",
        &json!({
            "id": id,
            "design": design,
            "expected_price": expected_price,
            "request_id": req_id,
        }),
    )
}

pub fn remove_keepsake(id: &str) -> Result<Value, String> {
    rspc_mutation_result("keepsakes_remove", &json!(id))
}

pub fn pin_keepsake(id: &str, slot: Option<i32>) -> Result<Value, String> {
    rspc_mutation_result("keepsakes_pin", &json!({ "id": id, "slot": slot }))
}

pub fn set_keepsake_wall(id: &str, group_id: &str, on: bool) -> Result<Value, String> {
    rspc_mutation_result(
        "keepsakes_set_wall",
        &json!({ "id": id, "group_id": group_id, "on": on }),
    )
}

pub fn withdraw_keepsake(id: Option<&str>, message_id: Option<&str>) -> Result<Value, String> {
    rspc_mutation_result(
        "keepsakes_withdraw",
        &json!({ "id": id, "message_id": message_id }),
    )
}

// ── Profile Page (`/u/[name]`) & Wall ──

pub fn fetch_profile_page(username: &str) -> Option<Value> {
    rspc_query("profile_page_get", Some(&json!(username)))
}

pub fn save_profile_page(payload: &Value) -> Result<Value, String> {
    rspc_mutation_result("profile_page_save", payload)
}

pub fn post_profile_wall(owner_id: &str, body: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "profile_wall_post",
        &json!({ "owner_id": owner_id, "body": body }),
    )
}

pub fn delete_profile_wall(post_id: &str) -> Result<Value, String> {
    rspc_mutation_result("profile_wall_delete", &json!({ "post_id": post_id }))
}

pub fn fetch_profile_page_friends() -> Option<Value> {
    rspc_query("profile_page_friends", None)
}

pub fn fetch_profile_head_to_head(user_id: &str, other_id: Option<&str>) -> Option<Value> {
    rspc_query(
        "profile_head_to_head",
        Some(&json!({ "user_id": user_id, "other_id": other_id })),
    )
}

// ── Requests, Threads & Schedule ──

pub fn act_on_request(report_id: &str, act: Value) -> Result<Value, String> {
    rspc_mutation_result(
        "requests_act",
        &json!({ "report_id": report_id, "act": act }),
    )
}

pub fn fetch_request_thread(report_id: &str) -> Option<Value> {
    rspc_query("requests_thread", Some(&json!(report_id)))
}

pub fn reply_request_thread(report_id: &str, text: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "requests_reply",
        &json!({ "report_id": report_id, "text": text }),
    )
}

pub fn mark_request_thread_read(report_id: &str) {
    let _ = rspc_mutation("requests_thread_read", &json!(report_id));
}

pub fn fetch_request_live(report_id: &str) -> Option<Value> {
    rspc_query("requests_live", Some(&json!(report_id)))
}

pub fn fetch_schedule_mine() -> Option<Value> {
    rspc_query("schedule_mine", None)
}

pub fn fetch_schedule_following() -> Option<Value> {
    rspc_query("schedule_following", None)
}

pub fn fetch_schedule_lobby_choices() -> Option<Value> {
    rspc_query("schedule_lobby_choices", None)
}

pub fn create_schedule_session(payload: &Value) -> Result<Value, String> {
    rspc_mutation_result("schedule_create", payload)
}

pub fn cancel_schedule_session(session_id: &str) -> Result<Value, String> {
    rspc_mutation_result("schedule_cancel", &json!(session_id))
}

pub fn rsvp_schedule_session(session_id: &str, state: Option<&str>) -> Result<Value, String> {
    rspc_mutation_result(
        "schedule_rsvp",
        &json!({ "session_id": session_id, "state": state }),
    )
}

pub fn follow_user_schedule(user_id: &str, on: bool) -> Result<Value, String> {
    rspc_mutation_result("schedule_follow", &json!({ "user_id": user_id, "on": on }))
}

// ── Hub Builder & Made Activities & Shared Sims ──

pub fn fetch_builder_hubs() -> Option<Value> {
    rspc_query("hub_builder_hubs", None)
}

pub fn fetch_builder_state(niche_id: &str) -> Option<Value> {
    rspc_query("hub_builder_state", Some(&json!({ "niche_id": niche_id })))
}

pub fn fetch_builder_pages(niche_id: &str) -> Option<Value> {
    rspc_query("hub_builder_pages", Some(&json!({ "niche_id": niche_id })))
}

pub fn fetch_builder_datasets(niche_id: &str) -> Option<Value> {
    rspc_query("hub_builder_datasets", Some(&json!({ "niche_id": niche_id })))
}

pub fn fetch_builder_hosts(niche_id: &str) -> Option<Value> {
    rspc_query("hub_builder_hosts", Some(&json!({ "niche_id": niche_id })))
}

pub fn post_builder_message(
    niche_id: &str,
    body: &str,
    card_id: Option<&str>,
    idea: bool,
) -> Result<Value, String> {
    rspc_mutation_result(
        "hub_builder_post",
        &json!({
            "niche_id": niche_id,
            "body": body,
            "card_id": card_id,
            "idea": idea,
        }),
    )
}

pub fn builder_card_action(op: &str, id_key: &str, id_val: &str) -> Result<Value, String> {
    rspc_mutation_result(op, &json!({ id_key: id_val }))
}

pub fn builder_publish(change_id: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "hub_builder_publish",
        &json!({ "change_id": change_id, "reviewed": true }),
    )
}

pub fn builder_request_access(niche_id: &str, note: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "hub_builder_request_access",
        &json!({ "niche_id": niche_id, "note": note }),
    )
}

pub fn fetch_my_made_activities() -> Option<Value> {
    rspc_query("activity_mine", None)
}

pub fn create_made_activity(description: &str) -> Result<Value, String> {
    rspc_mutation_result("activity_create", &json!({ "description": description }))
}

pub fn fork_made_activity(activity_id: &str) -> Result<Value, String> {
    rspc_mutation_result("activity_fork", &json!({ "activity_id": activity_id }))
}

pub fn fetch_made_shared(code: &str) -> Option<Value> {
    rspc_query("made_shared", Some(&json!({ "code": code })))
}

// ── Chat Library, Polls, Read Markers, Commands, Groups, Invites, Moderation, Reports, Contracts ──

pub fn fetch_chat_library(chat_id: &str, kind: &str, query: Option<&str>) -> Option<Value> {
    rspc_query(
        "chat_library",
        Some(&json!({
            "chat_id": chat_id,
            "kind": kind,
            "before": null,
            "query": query,
            "limit": 40,
        })),
    )
}

pub fn create_chat_poll(chat_id: &str, text: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "chat_poll_create",
        &json!({ "chat_id": chat_id, "text": text }),
    )
}

pub fn vote_chat_poll(message_id: &str, option: i32) -> Result<Value, String> {
    rspc_mutation_result(
        "chat_poll_vote",
        &json!({ "message_id": message_id, "option": option }),
    )
}

pub fn fetch_chat_poll_results(message_id: &str) -> Option<Value> {
    rspc_query("chat_poll_results", Some(&json!(message_id)))
}

pub fn fetch_read_marker(chat_id: &str) -> Option<Value> {
    rspc_query("read_marker_get", Some(&json!(chat_id)))
}

pub fn update_read_marker(chat_id: &str, message_id: &str) {
    let _ = rspc_mutation(
        "read_marker_update",
        &json!({ "chat_id": chat_id, "message_id": message_id }),
    );
}

pub fn fetch_all_unread_counts() -> Option<Value> {
    rspc_query("read_marker_all_unread_counts", None)
}

pub fn fetch_commands_list() -> Option<Value> {
    rspc_query("command_list", None)
}

/// Runs a server slash command (`libs/js-sdk/src/command.ts` + `command-place.ts`).
/// Strips the leading `/cmd ` prefix for `inputs.text` / `context.text`, always passes
/// `niche_id` when available, and passes `chat_id` only when `place == "chat"`.
pub fn run_slash_command(
    command_id: &str,
    raw_input: &str,
    niche_id: Option<&str>,
    chat_id: Option<&str>,
    place: &str,
) -> Result<Value, String> {
    let trimmed = raw_input.trim_start();
    let text = if let Some(rest) = trimmed.strip_prefix('/') {
        rest.split_once(char::is_whitespace)
            .map(|(_, args)| args.trim_start())
            .unwrap_or("")
    } else {
        trimmed
    };
    let mut ctx = serde_json::Map::new();
    if let Some(nid) = niche_id.filter(|s| !s.is_empty()) {
        ctx.insert("niche_id".into(), Value::String(nid.to_string()));
    }
    if place == "chat" {
        if let Some(cid) = chat_id.filter(|s| !s.is_empty()) {
            ctx.insert("chat_id".into(), Value::String(cid.to_string()));
        }
    }
    ctx.insert("text".into(), Value::String(text.to_string()));
    rspc_mutation_result(
        "command_run",
        &json!({
            "command_id": command_id,
            "inputs": { "text": text },
            "context": Value::Object(ctx),
        }),
    )
}

/// Grant tickets via `/give @user amount reason` (`apps/tawks/src/lib/give-tickets.svelte.ts`).
pub fn give_tickets(
    recipient: &str,
    amount: u64,
    reason: Option<&str>,
    request_id: &str,
) -> Result<Value, String> {
    let mut payload = serde_json::Map::new();
    payload.insert("recipient".into(), Value::String(recipient.to_string()));
    payload.insert("amount".into(), json!(amount));
    if let Some(r) = reason.filter(|s| !s.trim().is_empty()) {
        payload.insert("reason".into(), Value::String(r.trim().to_string()));
    }
    payload.insert("request_id".into(), Value::String(request_id.to_string()));
    rspc_mutation_result("tickets_give", &Value::Object(payload))
}

pub fn fetch_friend_group(group_id: &str) -> Option<Value> {
    rspc_query("friend_group_get", Some(&json!(group_id)))
}

pub fn update_friend_group(group_id: &str, name: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "friend_group_update",
        &json!({ "group_id": group_id, "name": name }),
    )
}

pub fn delete_friend_group(group_id: &str) -> Result<Value, String> {
    rspc_mutation_result("friend_group_delete", &json!(group_id))
}

pub fn invite_to_friend_group(group_id: &str, user_id: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "friend_group_invite",
        &json!({ "group_id": group_id, "user_id": user_id }),
    )
}

pub fn fetch_friend_group_invite_candidates(group_id: &str) -> Option<Value> {
    rspc_query("friend_group_invite_candidates", Some(&json!(group_id)))
}

pub fn invite_many_to_friend_group(group_id: &str, user_ids: &[String]) -> Result<Value, String> {
    rspc_mutation_result(
        "friend_group_invite_many",
        &json!({ "group_id": group_id, "user_ids": user_ids }),
    )
}

pub fn fetch_friend_group_pending_invites(group_id: &str) -> Option<Value> {
    rspc_query("friend_group_pending_invites", Some(&json!(group_id)))
}

pub fn revoke_friend_group_invitation(invite_id: &str) -> Result<Value, String> {
    rspc_mutation_result("friend_group_invitation_revoke", &json!(invite_id))
}

pub fn fetch_friend_group_invitations() -> Option<Value> {
    rspc_query("friend_group_invitation_list", None)
}

pub fn accept_friend_group_invitation(invite_id: &str) -> Result<Value, String> {
    rspc_mutation_result("friend_group_invitation_accept", &json!(invite_id))
}

pub fn decline_friend_group_invitation(invite_id: &str) -> Result<Value, String> {
    rspc_mutation_result("friend_group_invitation_decline", &json!(invite_id))
}

pub fn remove_friend_group_member(group_id: &str, user_id: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "friend_group_remove_member",
        &json!({ "group_id": group_id, "user_id": user_id }),
    )
}

pub fn transfer_friend_group_ownership(group_id: &str, new_owner_id: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "friend_group_transfer_ownership",
        &json!({ "group_id": group_id, "new_owner_id": new_owner_id }),
    )
}

pub fn join_niche(niche_id: &str) -> Result<Value, String> {
    rspc_mutation_result("niche_join", &json!(niche_id))
}

pub fn fetch_niche_invite_candidates(niche_id: &str) -> Option<Value> {
    rspc_query("niche_invite_candidates", Some(&json!(niche_id)))
}

pub fn invite_to_niche(niche_id: &str, user_ids: &[String]) -> Result<Value, String> {
    rspc_mutation_result(
        "niche_invite",
        &json!({ "niche_id": niche_id, "user_ids": user_ids }),
    )
}

pub fn fetch_niche_invitations() -> Option<Value> {
    rspc_query("niche_invitation_list", None)
}

pub fn accept_niche_invitation(invite_id: &str) -> Result<Value, String> {
    rspc_mutation_result("niche_invitation_accept", &json!(invite_id))
}

pub fn decline_niche_invitation(invite_id: &str) -> Result<Value, String> {
    rspc_mutation_result("niche_invitation_decline", &json!(invite_id))
}

pub fn create_invite_link(
    niche_id: Option<&str>,
    friend_group_id: Option<&str>,
    max_uses: Option<i32>,
) -> Result<Value, String> {
    rspc_mutation_result(
        "invite_create",
        &json!({
            "niche_id": niche_id,
            "friend_group_id": friend_group_id,
            "max_uses": max_uses,
            "expires_at": null,
        }),
    )
}

pub fn fetch_invite_list(niche_id: Option<&str>, friend_group_id: Option<&str>) -> Option<Value> {
    rspc_query(
        "invite_list",
        Some(&json!({ "niche_id": niche_id, "friend_group_id": friend_group_id })),
    )
}

pub fn revoke_invite_link(code: &str) -> Result<Value, String> {
    rspc_mutation_result("invite_revoke", &json!(code))
}

pub fn block_user(user_id: &str) -> Result<Value, String> {
    rspc_mutation_result("user_block", &json!(user_id))
}

pub fn unblock_user(user_id: &str) -> Result<Value, String> {
    rspc_mutation_result("user_unblock", &json!(user_id))
}

pub fn fetch_blocked_users() -> Option<Value> {
    rspc_query("user_block_list", None)
}

pub fn file_report(kind: &str, id: &str, reason: &str, note: Option<&str>) -> Result<Value, String> {
    rspc_mutation_result(
        "report_file",
        &json!({
            "kind": kind,
            "id": id,
            "reason": reason,
            "note": note,
        }),
    )
}

pub fn fetch_reports_list(status: &str) -> Option<Value> {
    rspc_query("reports_list", Some(&json!(status)))
}

pub fn act_on_moderation_report(target_key: &str, act: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "reports_act",
        &json!({ "target_key": target_key, "act": act }),
    )
}

pub fn fetch_person_can(user_id: &str) -> Option<Value> {
    rspc_query("person_can", Some(&json!({ "user_id": user_id })))
}

pub fn send_lobby_invite(lobby_id: &str, user_id: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "lobby_invite",
        &json!({ "lobby_id": lobby_id, "user_id": user_id }),
    )
}

pub fn fetch_follow_list_for_niche(niche_id: &str) -> Option<Value> {
    rspc_query("follow_list_for_niche", Some(&json!({ "niche_id": niche_id })))
}

pub fn fetch_flair_welcome_info(niche_id: &str) -> Option<Value> {
    rspc_query("flair_welcome_info", Some(&json!(niche_id)))
}

pub fn toggle_follow_channel(channel_id: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "follow_toggle",
        &json!({ "followable_type": "channel", "followable_id": channel_id, "notify_level": null }),
    )
}

pub fn unfollow_channel(channel_id: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "follow_unfollow",
        &json!({ "followable_type": "channel", "followable_id": channel_id }),
    )
}

pub fn set_chat_mute(chat_id: &str, minutes: Option<i32>) -> Result<Value, String> {
    rspc_mutation_result(
        "notification_mute_set",
        &json!({ "chat_id": chat_id, "minutes": minutes }),
    )
}

pub fn fetch_niche_notification_settings(niche_id: &str) -> Option<Value> {
    rspc_query("notifications_get_niche_settings", Some(&json!(niche_id)))
}

pub fn update_niche_notification_settings(payload: &Value) -> Result<Value, String> {
    rspc_mutation_result("notifications_update_niche_settings", payload)
}

pub fn fetch_flair_list(niche_id: &str) -> Option<Value> {
    rspc_query("flair_list", Some(&json!(niche_id)))
}

pub fn set_my_flair(niche_id: &str, flair_id: Option<&str>) -> Result<Value, String> {
    rspc_mutation_result(
        "flair_set_mine",
        &json!({ "niche_id": niche_id, "flair_id": flair_id }),
    )
}

pub fn set_my_flair_text(niche_id: &str, text: Option<&str>) -> Result<Value, String> {
    rspc_mutation_result(
        "flair_set_my_text",
        &json!({ "niche_id": niche_id, "text": text }),
    )
}

pub fn fetch_moderation_bans(niche_id: &str) -> Option<Value> {
    rspc_query("moderation_list_bans", Some(&json!(niche_id)))
}

pub fn unban_moderation_entry(ban_id: &str) -> Result<Value, String> {
    rspc_mutation_result("moderation_unban", &json!(ban_id))
}

pub fn rename_lobby(lobby_id: &str, name: &str) -> Result<Value, String> {
    rspc_mutation_result(
        "lobby_rename",
        &json!({ "lobby_id": lobby_id, "name": name }),
    )
}

pub fn set_lobby_access(
    lobby_id: &str,
    access: &str,
    group_id: Option<&str>,
) -> Result<Value, String> {
    rspc_mutation_result(
        "lobby_set_access",
        &json!({ "lobby_id": lobby_id, "access": access, "group_id": group_id }),
    )
}

pub fn fetch_lobby_sharing(lobby_id: &str) -> Option<Value> {
    rspc_query("lobby_sharing", Some(&json!(lobby_id)))
}

pub fn set_lobby_sharing(
    lobby_id: &str,
    friends: bool,
    group_ids: &[String],
    hub_id: Option<&str>,
    link: bool,
) -> Result<Value, String> {
    rspc_mutation_result(
        "lobby_set_sharing",
        &json!({
            "lobby_id": lobby_id,
            "sharing": {
                "friends": friends,
                "group_ids": group_ids,
                "hub_id": hub_id,
                "link": link,
            }
        }),
    )
}

pub fn fetch_lobby_share_hubs() -> Option<Value> {
    rspc_query("lobby_share_hubs", None)
}

pub fn fetch_lobby_access(lobby_id: &str) -> Option<Value> {
    rspc_query("lobby_access", Some(&json!(lobby_id)))
}

pub fn fetch_sound_kit_lobby(lobby_id: &str) -> Option<Value> {
    rspc_query("sound_kit_lobby", Some(&json!(lobby_id)))
}

pub fn set_sound_kit_lobby(lobby_id: &str, enabled: bool) -> Result<Value, String> {
    rspc_mutation_result(
        "sound_kit_set_lobby",
        &json!({ "lobby_id": lobby_id, "enabled": enabled }),
    )
}

pub fn close_lobby_result(lobby_id: &str) -> Result<Value, String> {
    rspc_mutation_result("lobby_close", &json!(lobby_id))
}

pub fn reset_lobby_link(lobby_id: &str) -> Result<Value, String> {
    rspc_mutation_result("lobby_link_reset", &json!(lobby_id))
}

pub fn add_lobby_workflow(lobby_id: &str, workflow_definition_id: &str, name: &str) -> Result<Value, String> {
    rspc_query(
        "lobby_add_workflow",
        Some(&json!({
            "lobby_id": lobby_id,
            "workflow_definition_id": workflow_definition_id,
            "name": name,
        })),
    )
    .ok_or_else(|| "Failed to add lobby workflow".to_string())
}

pub fn fetch_game_invite(session_id: &str) -> Option<Value> {
    rspc_query("game_invite_find", Some(&json!(session_id)))
}

pub fn fetch_game_invite_chat_options(chat_id: &str) -> Option<Value> {
    rspc_query("game_invite_chat_options", Some(&json!(chat_id)))
}

pub fn fetch_nhl_contracts_overview() -> Option<Value> {
    rspc_query("nhl_contracts_overview", None)
}

pub fn fetch_nhl_contracts_changes() -> Option<Value> {
    rspc_query("nhl_contracts_changes", None)
}

pub fn fetch_lobby_panel() -> Option<Value> {
    rspc_query("lobby_panel", None)
}

pub fn fetch_lobby_page(lobby_id: &str) -> Option<Value> {
    rspc_query("lobby_page", Some(&json!(lobby_id)))
}

#[allow(dead_code)]
pub fn fetch_my_lobbies() -> Option<Value> {
    rspc_query("lobby_mine", None)
}

pub fn fetch_lobby_activities(lobby_id: Option<&str>) -> Option<Value> {
    if let Some(id) = lobby_id.filter(|s| !s.is_empty() && !s.starts_with("local-")) {
        if let Some(v) = rspc_query("activity_list_for_lobby", Some(&json!(id))) {
            if v.as_array().map(|a| !a.is_empty()).unwrap_or(false) {
                return Some(v);
            }
        }
    }
    rspc_query("activity_list_for_niche", Some(&json!("tawks")))
}

pub fn set_lobby_activity_enabled(
    lobby_id: &str,
    workflow_id: &str,
    enabled: bool,
) -> Result<Value, String> {
    rspc_mutation_result(
        "activity_set_lobby_enabled",
        &json!({
            "lobby_id": lobby_id,
            "workflow_id": workflow_id,
            "enabled": enabled,
        }),
    )
}

pub fn fetch_activity_info(workflow_id: &str) -> Option<Value> {
    rspc_query("activity_find", Some(&json!(workflow_id)))
}

pub fn fetch_made_arcade() -> Option<Value> {
    rspc_query("made_arcade", None)
}

pub fn fetch_prediction_lobby(lobby_id: &str) -> Option<Value> {
    rspc_query("prediction_lobby", Some(&json!({ "lobby_id": lobby_id })))
}

pub fn mutate_prediction_open(args: &Value) -> Option<Value> {
    rspc_mutation("prediction_open", args)
}

pub fn mutate_prediction_stake(prediction_id: &str, outcome_id: &str, amount: i64) -> Option<Value> {
    rspc_mutation(
        "prediction_stake",
        &json!({
            "prediction_id": prediction_id,
            "outcome_id": outcome_id,
            "amount": amount,
        }),
    )
}

pub fn mutate_prediction_lock(prediction_id: &str) -> Option<Value> {
    rspc_mutation("prediction_lock", &json!({ "prediction_id": prediction_id }))
}

pub fn mutate_prediction_resolve(prediction_id: &str, outcome_id: &str) -> Option<Value> {
    rspc_mutation(
        "prediction_resolve",
        &json!({ "prediction_id": prediction_id, "outcome_id": outcome_id }),
    )
}

pub fn mutate_prediction_cancel(prediction_id: &str) -> Option<Value> {
    rspc_mutation("prediction_cancel", &json!({ "prediction_id": prediction_id }))
}

#[allow(dead_code)]
pub fn mutate_prediction_join(prediction_id: &str) -> Option<Value> {
    rspc_mutation("prediction_join", &json!({ "prediction_id": prediction_id }))
}

#[allow(dead_code)]
pub fn mutate_prediction_leave(prediction_id: &str) -> Option<Value> {
    rspc_mutation("prediction_leave", &json!({ "prediction_id": prediction_id }))
}

pub fn set_lobby_game_workflow(lobby_id: &str, workflow_id: Option<&str>) -> Option<Value> {
    rspc_mutation(
        "lobby_set_game_workflow",
        &json!({ "lobby_id": lobby_id, "workflow_definition_id": workflow_id }),
    )
}

pub fn start_lobby(name: &str) -> Option<Value> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        // Web parity (`lobbies-panel.svelte.ts:177`): omit `name` so the server uses the user's
        // saved lobby name (e.g. "GET IN HERE") instead of overwriting it with "<user>'s lobby".
        rspc_mutation("lobby_start", &json!({}))
    } else {
        rspc_mutation("lobby_start", &json!({ "name": trimmed, "sharing": null }))
    }
}

#[allow(dead_code)]
pub fn close_lobby(lobby_id: &str) -> Option<Value> {
    rspc_mutation("lobby_close", &json!(lobby_id))
}

// ── Workflows & Pages (`tiles`, `feed`, `post`) ──

/// Start or resume a channel's live workflow and receive its full `WorkflowResource` JSON.
pub fn start_channel_workflow(channel_id: &str) -> Option<Value> {
    rspc_query(
        "channel_start_workflow",
        Some(&json!({ "channel_id": channel_id, "input": {} })),
    )
}

/// Start a fresh page workflow for any channel (`tiles`, `feed`, `post`), matching
/// `apps/tawks/src/lib/components/channel/workflow.svelte:93`, falling back to
/// `channel_start_workflow` if a racing state transition reports missing instance.
pub fn start_channel_page_workflow(channel_id: &str) -> Option<Value> {
    rspc_query(
        "channel_start_page_workflow",
        Some(&json!({ "channel_id": channel_id, "input": {} })),
    )
    .or_else(|| start_channel_workflow(channel_id))
}

/// Start a built-in first-party server workflow by canonical ID (e.g. `wf-settings-privacy-`, `wf-schedule-`).
pub fn start_builtin_workflow(workflow_id: &str, input: Option<&Value>) -> Option<Value> {
    let input_obj = input
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    rspc_mutation(
        "workflow_start",
        &json!({
            "workflow_id": workflow_id,
            "input": Value::Object(input_obj),
        }),
    )
}

/// Start or resume a shared lobby/activity workflow (`workflow_start_or_resume`, matching
/// Web's `client.workflow.startOrResume`), falling back to `workflow_start` if needed.
pub fn start_or_resume_workflow(workflow_id: &str, input: Option<&Value>) -> Option<Value> {
    let input_obj = input
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let payload = json!({
        "workflow_id": workflow_id,
        "input": Value::Object(input_obj),
    });
    rspc_mutation("workflow_start_or_resume", &payload)
        .or_else(|| rspc_mutation("workflow_start", &payload))
}

/// Fetch the latest live `WorkflowResource` snapshot for an active workflow instance.
pub fn find_workflow(instance_id: &str) -> Option<Value> {
    rspc_query("workflow_find", Some(&json!(instance_id)))
}

/// Dispatch a live `workflow_process_action` to the running Tawks `rspc` server.
pub fn dispatch_live_workflow_action(
    instance_id: &str,
    action_id: &str,
    payload: &HashMap<String, Value>,
) -> bool {
    rspc_mutation(
        "workflow_process_action",
        &json!({
            "instance_id": instance_id,
            "action_id": action_id,
            "inputs": payload,
        }),
    )
    .is_some()
}

static GIF_SEARCH_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn next_gif_search_seq() -> u64 {
    GIF_SEARCH_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
}

pub fn is_latest_gif_search_seq(seq: u64) -> bool {
    GIF_SEARCH_SEQ.load(std::sync::atomic::Ordering::SeqCst) == seq
}

/// Search or fetch trending GIFs via Tawks's `/api/gifs/search` KLIPY proxy.
/// Returns `Ok(Vec<(id, preview_url, full_url)>)` or `Err(message)`.
pub fn search_gifs(query: &str, limit: usize) -> Result<Vec<(String, String, String)>, String> {
    if std::env::var("TAWKS_OFFLINE").ok().as_deref() == Some("1") {
        return Err("GIF search is unavailable in offline mode.".into());
    }
    let lim = limit.clamp(1, 50);
    let encoded_q = percent_encode(query.trim());
    let primary_base = web_base_url();
    let mut bases = vec![primary_base.clone()];
    if primary_base != PROD_WEB_URL {
        bases.push(PROD_WEB_URL.to_string());
    }
    let mut last_err = String::from("GIF search is unavailable right now.");
    for (idx, base) in bases.iter().enumerate() {
        let url = format!("{base}/api/gifs/search?q={encoded_q}&limit={lim}");
        let mut req = http_agent()
            .get(&url)
            .set("User-Agent", USER_AGENT)
            .set("Accept", "application/json");
        if let Some(tok) = access_token() {
            req = req
                .set("Authorization", &format!("Bearer {tok}"))
                .set("Cookie", &format!("access_token={tok}"));
        }
        let resp = match req.call() {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) => {
                let msg = r
                    .into_json::<Value>()
                    .ok()
                    .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(|s| s.to_string()))
                    .unwrap_or_else(|| format!("GIF search failed (HTTP {code})"));
                last_err = msg;
                if code == 503 && idx + 1 < bases.len() {
                    continue;
                }
                return Err(last_err);
            }
            Err(e) => {
                last_err = format!("GIF search unavailable: {e}");
                if idx + 1 < bases.len() {
                    continue;
                }
                return Err(last_err);
            }
        };
        let body: Value = resp
            .into_json()
            .map_err(|e| format!("Invalid GIF response: {e}"))?;
        let mut out = Vec::new();
        if let Some(arr) = body.get("gifs").and_then(|v| v.as_array()) {
            for g in arr {
                let url = g.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
                if url.is_empty() {
                    continue;
                }
                let preview = g
                    .get("preview")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(url);
                let id = g
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(url);
                out.push((id.to_string(), preview.to_string(), url.to_string()));
            }
        }
        return Ok(out);
    }
    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_unauthorized_rspc_error_payloads() {
        let err_401 = json!({
            "result": { "type": "error", "data": { "code": 401, "message": "Unauthorized" } }
        });
        let err_expired = json!({
            "result": { "type": "error", "data": { "code": 500, "message": "Token expired" } }
        });
        let err_500 = json!({
            "result": { "type": "error", "data": { "code": 500, "message": "internal server error" } }
        });
        let ok = json!({
            "result": { "type": "response", "data": { "id": "ok" } }
        });
        assert!(is_unauthorized_rspc_error(&err_401));
        assert!(is_unauthorized_rspc_error(&err_expired));
        assert!(!is_unauthorized_rspc_error(&err_500));
        assert!(!is_unauthorized_rspc_error(&ok));
    }

    #[test]
    fn stale_jwt_recovers_automatically_on_rspc_query() {
        // Poison the cached access token with an invalid/expired JWT and confirm rspc_query
        // auto-refreshes via `force_refresh_access_token` and succeeds!
        if api_base_url().is_none() {
            return;
        }
        if let Ok(mut g) = ACCESS_TOKEN.get_or_init(|| Mutex::new(None)).lock() {
            *g = Some("eyJhbGciOiJSUzI1NiJ9.expired-bogus-jwt.sig".into());
        }
        let who = fetch_whoami();
        assert!(
            who.is_some(),
            "rspc_query should auto-refresh expired JWT on 401 and return live auth_whoami"
        );
    }

    #[test]
    fn parses_device_link_and_tauri_auth_deep_links() {
        assert_eq!(
            extract_device_link_code("https://tawks.app/link/AbCd2345EfGh/?x=1"),
            "abcd2345efgh"
        );
        assert_eq!(extract_device_link_code("  XyZ98765  "), "xyz98765");
        let deep = "tawks://auth/%7B%22access_token%22%3A%22tok1%22%2C%22refresh_token%22%3A%22ref1%22%7D/";
        let rest = deep.strip_prefix("tawks://auth/").unwrap().trim_end_matches('/');
        let decoded = percent_decode_str(rest);
        let parsed: Value = serde_json::from_str(&decoded).unwrap();
        assert_eq!(parsed["access_token"], "tok1");
        assert_eq!(parsed["refresh_token"], "ref1");
    }

    #[test]
    fn parses_invite_codes_from_urls_and_bare_strings() {
        assert_eq!(
            extract_invite_code("https://tawks.app/accept-invite/INV123abc/?foo=1"),
            "INV123abc"
        );
        assert_eq!(
            extract_invite_code("http://dev.tawks.local:22590/accept-invite/xyz-999"),
            "xyz-999"
        );
        assert_eq!(
            extract_invite_code("http://dev.tawks.local:22590/signup?invite=Code42&app_redirect=true"),
            "Code42"
        );
        assert_eq!(extract_invite_code("  bareCode  "), "bareCode");
    }
}
