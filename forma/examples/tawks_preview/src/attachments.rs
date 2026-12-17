//! Native OS file picker, drag-and-drop & clipboard attachment bridge, and async Tawks uploader.

use crate::stack::{self, UploadedAttachment};
#[cfg(target_os = "macos")]
use std::collections::HashMap;
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(target_os = "macos")]
use std::sync::{Mutex, OnceLock};

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn forma_open_file_picker(
        req_id: u64,
        cb: extern "C" fn(u64, *const std::ffi::c_char),
    );
    fn forma_read_clipboard_file(out_buf: *mut std::ffi::c_char, out_cap: i32) -> i32;
}

#[cfg(target_os = "macos")]
type PickCallback = Box<dyn FnOnce(Vec<PathBuf>) + Send + 'static>;

#[cfg(target_os = "macos")]
static PICK_SEQ: AtomicU64 = AtomicU64::new(1);
#[cfg(target_os = "macos")]
static PICK_PENDING: OnceLock<Mutex<HashMap<u64, PickCallback>>> = OnceLock::new();

#[cfg(target_os = "macos")]
extern "C" fn macos_file_pick_trampoline(req_id: u64, paths_utf8: *const std::ffi::c_char) {
    let raw = if paths_utf8.is_null() {
        String::new()
    } else {
        unsafe { std::ffi::CStr::from_ptr(paths_utf8) }
            .to_string_lossy()
            .into_owned()
    };
    let paths: Vec<PathBuf> = raw
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    let cb = PICK_PENDING
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&req_id));
    if let Some(cb) = cb {
        cb(paths);
    }
}

/// Register the OS clipboard image/file reader with `forma-core` so Cmd+V / Ctrl+V
/// automatically attaches screenshots and copied files into chat!
pub fn register_clipboard_file_reader() {
    #[cfg(target_os = "macos")]
    {
        forma_core::set_clipboard_file_reader(read_macos_clipboard_file);
    }
}

#[cfg(target_os = "macos")]
fn read_macos_clipboard_file() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let mut buf = [0u8; 4096];
    let ok = unsafe { forma_read_clipboard_file(buf.as_mut_ptr() as *mut std::ffi::c_char, buf.len() as i32) };
    if ok == 0 {
        return None;
    }
    let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let s = std::str::from_utf8(&buf[..nul]).ok()?.trim();
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

/// Open the native OS file picker without blocking the UI loop. Calls `on_picked` on the UI thread.
pub fn open_file_picker(on_picked: impl FnOnce(Vec<PathBuf>) + Send + 'static) {
    if cfg!(test) {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let req_id = PICK_SEQ.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut map) = PICK_PENDING.get_or_init(|| Mutex::new(HashMap::new())).lock() {
            map.insert(req_id, Box::new(on_picked));
        }
        unsafe {
            forma_open_file_picker(req_id, macos_file_pick_trampoline);
        }
        return;
    }

    #[cfg(not(target_os = "macos"))]
    {
        forma_core::spawn_bg(move || {
            let paths = pick_files_non_macos();
            on_picked(paths);
        });
    }
}

#[cfg(not(target_os = "macos"))]
fn pick_files_non_macos() -> Vec<PathBuf> {
    use std::process::Command;
    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Multiselect = $true; if ($d.ShowDialog() -eq 'OK') { $d.FileNames -join \"`n\" }";
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
        {
            if out.status.success() {
                return String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .collect();
            }
        }
        return Vec::new();
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(out) = Command::new("zenity")
            .args(["--file-selection", "--multiple", "--separator=\n"])
            .output()
        {
            if out.status.success() {
                return String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .collect();
            }
        }
        if let Ok(out) = Command::new("kdialog")
            .args(["--getopenfilename", ".", "--multiple", "--separate-output"])
            .output()
        {
            if out.status.success() {
                return String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .collect();
            }
        }
        Vec::new()
    }
}

pub fn guess_mime_from_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("avif") => "image/avif",
        Some("mp4" | "m4v") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("flac") => "audio/flac",
        Some("m4a") => "audio/mp4",
        Some("pdf") => "application/pdf",
        Some("txt" | "md" | "log") => "text/plain",
        Some("json") => "application/json",
        Some("csv") => "text/csv",
        Some("rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "c" | "cpp" | "h" | "svelte" | "html" | "css" | "toml" | "yaml" | "yml") => "text/plain",
        Some("zip") => "application/zip",
        Some("gz" | "tgz") => "application/gzip",
        _ => "application/octet-stream",
    }
}

pub fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

pub fn is_image_attachment(att: &UploadedAttachment) -> bool {
    att.content_type.starts_with("image/")
        || att
            .thumbnail_url
            .as_deref()
            .is_some_and(|u| !u.is_empty())
}

pub fn attachment_preview_src(att: &UploadedAttachment) -> String {
    if let Some(t) = att.thumbnail_url.as_deref().filter(|s| !s.is_empty()) {
        t.to_string()
    } else if att.content_type.starts_with("image/") {
        att.url.clone()
    } else {
        String::new()
    }
}

/// Read a local file from disk and upload it to Tawks `/upload-attachment`.
pub fn upload_local_file(channel_id: &str, path: &Path) -> Result<UploadedAttachment, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read file: {e}"))?;
    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("attachment");
    let mime = guess_mime_from_path(path);
    stack::upload_chat_attachment(channel_id, filename, mime, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_mime_and_builds_valid_multipart_body() {
        assert_eq!(guess_mime_from_path(Path::new("shot.PNG")), "image/png");
        assert_eq!(guess_mime_from_path(Path::new("clip.mp4")), "video/mp4");
        assert_eq!(guess_mime_from_path(Path::new("notes.rs")), "text/plain");
        assert_eq!(guess_mime_from_path(Path::new("blob.bin")), "application/octet-stream");

        let body = stack::build_attachment_multipart(
            "TESTBOUNDARY",
            "chat-123",
            "hello.png",
            "image/png",
            b"\x89PNG\r\n",
        );
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("--TESTBOUNDARY\r\n"));
        assert!(text.contains("name=\"channel_id\"\r\n\r\nchat-123\r\n"));
        assert!(text.contains("name=\"file\"; filename=\"hello.png\""));
        assert!(text.contains("Content-Type: image/png"));
        assert!(text.ends_with("--TESTBOUNDARY--\r\n"));
    }
}
