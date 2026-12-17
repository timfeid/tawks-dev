//! Native `tawks://` deep-link handler & browser passkey login flow — 1:1 replacement
//! for Tauri's `tauri-plugin-deep-link` + `tauri-plugin-single-instance` on Linux.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

type AuthCallback = Box<dyn Fn(Result<String, String>) + Send + Sync + 'static>;
type NoticeCallback = Box<dyn Fn(String) + Send + Sync + 'static>;

static AUTH_CALLBACK: OnceLock<Mutex<Option<AuthCallback>>> = OnceLock::new();
static NOTICE_CALLBACK: OnceLock<Mutex<Option<NoticeCallback>>> = OnceLock::new();
static PENDING_URLS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static LISTENER_STARTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn socket_path() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir).join("forma-tawks-deep-link.sock");
        }
    }
    if let Some(base) = crate::stack::data_dir() {
        return base.join("deep-link.sock");
    }
    std::env::temp_dir().join(format!("forma-tawks-{}.sock", std::process::id()))
}

/// Register this Forma binary as the user's `x-scheme-handler/tawks` handler.
pub fn register_scheme_handler() {
    if cfg!(test) {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let Ok(home) = std::env::var("HOME") else {
            return;
        };
        let apps_dir = PathBuf::from(home).join(".local/share/applications");
        let _ = std::fs::create_dir_all(&apps_dir);
        let desktop_file = apps_dir.join("forma-tawks-handler.desktop");
        let exe_str = exe.to_string_lossy();
        let content = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Tawks (Forma)\n\
             Terminal=false\n\
             NoDisplay=true\n\
             MimeType=x-scheme-handler/tawks;\n\
             Exec=\"{exe_str}\" %u\n"
        );
        if std::fs::write(&desktop_file, content).is_ok() {
            let _ = std::process::Command::new("xdg-mime")
                .args(["default", "forma-tawks-handler.desktop", "x-scheme-handler/tawks"])
                .status();
            let _ = std::process::Command::new("update-desktop-database")
                .arg(&apps_dir)
                .status();
        }
    }
}

/// Called at the very start of `main()`.
/// Forwards `tawks://...` launches to an existing Forma window over Unix socket and returns `true`,
/// or applies launch auth tokens directly if no instance is running.
pub fn handle_cli_deep_link_if_present() -> bool {
    let url = std::env::args()
        .skip(1)
        .find(|a| a.starts_with("tawks://") || a.starts_with("intent://"));
    let Some(url) = url else {
        return false;
    };

    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;
        let sock = socket_path();
        if let Ok(mut stream) = UnixStream::connect(&sock) {
            let _ = writeln!(stream, "{url}");
            let _ = stream.flush();
            return true;
        }
    }

    if url.starts_with("tawks://auth/")
        || url.starts_with("intent://auth/")
        || url.contains("/link/")
    {
        if let Err(e) = crate::stack::redeem_device_link_code(&url) {
            eprintln!("[forma/deep-link] failed to apply launch auth link: {e}");
        }
    }
    false
}

/// Register the callback invoked on auth completion (`Ok(username)` or `Err(message)`).
pub fn set_auth_callback(cb: impl Fn(Result<String, String>) + Send + Sync + 'static) {
    if let Ok(mut slot) = AUTH_CALLBACK.get_or_init(|| Mutex::new(None)).lock() {
        *slot = Some(Box::new(cb));
    }
    let pending: Vec<String> = PENDING_URLS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|mut v| std::mem::take(&mut *v))
        .unwrap_or_default();
    for url in pending {
        handle_incoming_url(url);
    }
}

/// Dispatch an incoming OS deep link (e.g., from macOS `NSAppleEventManager` `kAEGetURL`).
/// If the UI auth callback isn't registered yet (cold launch via URL), queues it until ready.
pub fn dispatch_incoming_url(url: String) {
    let has_cb = AUTH_CALLBACK
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map(|g| g.is_some())
        .unwrap_or(false);
    if has_cb {
        handle_incoming_url(url);
    } else if let Ok(mut q) = PENDING_URLS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        q.push(url);
    }
}

/// Register an optional UI notice callback (e.g. toast when launching the browser).
pub fn set_notice_callback(cb: impl Fn(String) + Send + Sync + 'static) {
    if let Ok(mut slot) = NOTICE_CALLBACK.get_or_init(|| Mutex::new(None)).lock() {
        *slot = Some(Box::new(cb));
    }
}

fn emit_notice(msg: &str) {
    if let Ok(guard) = NOTICE_CALLBACK.get_or_init(|| Mutex::new(None)).lock() {
        if let Some(cb) = guard.as_ref() {
            cb(msg.to_string());
        }
    }
}

/// Start the background Unix socket listener receiving `tawks://...` links from the OS URL handler.
pub fn start_listener() {
    if cfg!(test) {
        return;
    }
    if LISTENER_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixListener;
        let sock = socket_path();
        if let Some(parent) = sock.parent() {
            let _ = std::fs::create_dir_all(parent);
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
        let _ = std::fs::remove_file(&sock);
        let listener = match UnixListener::bind(&sock) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[forma/deep-link] bind {:?} failed: {e}", sock);
                return;
            }
        };
        let _ = std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600));
        std::thread::Builder::new()
            .name("forma-deep-link".into())
            .spawn(move || {
                for incoming in listener.incoming().flatten() {
                    let mut reader = BufReader::new(incoming);
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok() {
                        let url = line.trim().to_string();
                        if !url.is_empty() {
                            handle_incoming_url(url);
                        }
                    }
                }
            })
            .ok();
    }
}

fn handle_incoming_url(url: String) {
    if url.starts_with("tawks://auth/")
        || url.starts_with("intent://auth/")
        || url.contains("/link/")
    {
        std::thread::spawn(move || {
            let res = crate::stack::redeem_device_link_code(&url);
            if let Ok(guard) = AUTH_CALLBACK.get_or_init(|| Mutex::new(None)).lock() {
                if let Some(cb) = guard.as_ref() {
                    cb(res);
                }
            }
        });
    }
}

fn spawn_system_browser(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://"))
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Refusing to open non-HTTP(S) URL".into());
    }
    open::that_detached(trimmed).map_err(|e| e.to_string())
}

/// Open `{site}/login?app_redirect=true` in the system browser (exact Tauri desktop flow).
pub fn launch_browser_login() {
    let site = crate::stack::web_base_url();
    let url = format!("{site}/login?app_redirect=true");
    emit_notice("Opening browser to sign in...");
    std::thread::spawn(move || {
        register_scheme_handler();
        if let Err(e) = spawn_system_browser(&url) {
            emit_notice(&format!("Could not open browser: {e}"));
        }
    });
}

/// Open `{site}/signup?app_redirect=true` (or with `&invite=<code>`) in the system browser.
pub fn launch_browser_signup() {
    launch_browser_signup_with_invite("");
}

/// Open `{site}/signup?invite=<code>&app_redirect=true` in the system browser.
pub fn launch_browser_signup_with_invite(code_or_url: &str) {
    let site = crate::stack::web_base_url();
    let code = crate::stack::extract_invite_code(code_or_url);
    let url = if code.is_empty() {
        format!("{site}/signup?app_redirect=true")
    } else {
        format!("{site}/signup?invite={code}&app_redirect=true")
    };
    emit_notice("Opening browser to sign up...");
    std::thread::spawn(move || {
        register_scheme_handler();
        if let Err(e) = spawn_system_browser(&url) {
            emit_notice(&format!("Could not open browser: {e}"));
        }
    });
}
