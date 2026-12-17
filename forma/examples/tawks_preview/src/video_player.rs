//! Inline chat video player & Reddit media embed enricher.
//!
//! - Enriches Reddit post URLs (`reddit.com/r/.../comments/...`) whose server-side OpenGraph
//!   scrape only returned `<title>Reddit</title>` with real post title, subreddit, poster image,
//!   and direct playable video stream URL (`vxreddit.com` OG tags + `reddit.com/oembed` fallback).
//! - Plays inline MP4/Reddit videos right inside chat cards via GPU `NodeKind::Canvas` +
//!   `ffmpeg` decode (video 30fps RGBA -> `upload_canvas_rgba`, stereo 48kHz PCM -> `sounds`),
//!   falling back to opening the video URL externally if `ffmpeg` is not installed.

use forma_core::{
    create_effect, create_signal, el_canvas, el_col, el_icon, el_image, el_row, el_stack,
    on_cleanup, with_ui, Align, Color, Corners, Edges, Justify, NodeId, Overflow, Size, StylePatch,
    StyleRule, StyleSheet,
};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedditPostMeta {
    pub url: String,
    pub subreddit: String,
    pub author: String,
    pub title: String,
    pub description: String,
    pub thumbnail_url: Option<String>,
    pub video_url: Option<String>,
    pub video_width: Option<u32>,
    pub video_height: Option<u32>,
}

#[derive(Clone, Debug)]
enum RedditCacheEntry {
    Pending,
    Ready(RedditPostMeta),
    Failed,
}

static REDDIT_CACHE: OnceLock<Mutex<HashMap<String, RedditCacheEntry>>> = OnceLock::new();
static DURATION_CACHE: OnceLock<Mutex<HashMap<String, f32>>> = OnceLock::new();
static ACTIVE_PLAY_GEN: AtomicU64 = AtomicU64::new(1);
static ACTIVE_PLAY_MUTED: AtomicBool = AtomicBool::new(false);

pub fn is_reddit_post_url(url: &str) -> bool {
    let lc = url.trim().to_ascii_lowercase();
    (lc.starts_with("https://") || lc.starts_with("http://"))
        && (lc.contains("reddit.com/r/") || lc.contains("reddit.com/comments/"))
        && lc.contains("/comments/")
}

pub fn subreddit_from_reddit_url(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    let idx = lower.find("/r/")?;
    let rest = &url[idx + 3..];
    let sub = rest.split('/').next()?.trim();
    if sub.is_empty() {
        None
    } else {
        Some(format!("r/{sub}"))
    }
}

pub fn canonical_embed_url(url: &str) -> String {
    let trimmed = url.trim();
    trimmed.trim_end_matches('/').to_ascii_lowercase()
}

fn unescape_html_basic(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace('\u{2060}', "")
        .trim()
        .to_string()
}

fn extract_meta_content(html: &str, attr: &str, key: &str) -> Option<String> {
    let needle_double = format!(r#"{attr}="{key}""#);
    let needle_single = format!(r#"{attr}='{key}'"#);
    let lower = html.to_ascii_lowercase();
    let start = lower
        .find(&needle_double.to_ascii_lowercase())
        .or_else(|| lower.find(&needle_single.to_ascii_lowercase()))?;
    // Inspect the enclosing <meta ...> tag
    let tag_start = html[..start].rfind('<').unwrap_or(start);
    let tag_end = html[start..].find('>').map(|i| start + i + 1).unwrap_or(html.len());
    let tag = &html[tag_start..tag_end];
    let tag_lc = tag.to_ascii_lowercase();
    if let Some(ci) = tag_lc.find("content=\"") {
        let val_start = ci + "content=\"".len();
        let val_end = tag[val_start..].find('"')?;
        let raw = &tag[val_start..val_start + val_end];
        let clean = unescape_html_basic(raw);
        if !clean.is_empty() {
            return Some(clean);
        }
    }
    if let Some(ci) = tag_lc.find("content='") {
        let val_start = ci + "content='".len();
        let val_end = tag[val_start..].find('\'')?;
        let raw = &tag[val_start..val_start + val_end];
        let clean = unescape_html_basic(raw);
        if !clean.is_empty() {
            return Some(clean);
        }
    }
    None
}

pub fn parse_vxreddit_og_html(orig_url: &str, html: &str) -> Option<RedditPostMeta> {
    let title = extract_meta_content(html, "property", "og:title")
        .or_else(|| extract_meta_content(html, "name", "twitter:title"))
        .unwrap_or_default();
    let description = extract_meta_content(html, "property", "og:description")
        .or_else(|| extract_meta_content(html, "name", "description"))
        .unwrap_or_default();
    let thumbnail_url = extract_meta_content(html, "property", "og:image")
        .or_else(|| extract_meta_content(html, "name", "twitter:image"));
    let video_url = extract_meta_content(html, "property", "og:video:secure_url")
        .or_else(|| extract_meta_content(html, "property", "og:video"))
        .or_else(|| extract_meta_content(html, "name", "twitter:player:stream"));
    let video_width = extract_meta_content(html, "property", "og:video:width")
        .or_else(|| extract_meta_content(html, "name", "twitter:player:width"))
        .and_then(|s| s.parse::<u32>().ok());
    let video_height = extract_meta_content(html, "property", "og:video:height")
        .or_else(|| extract_meta_content(html, "name", "twitter:player:height"))
        .and_then(|s| s.parse::<u32>().ok());

    if title.is_empty() && thumbnail_url.is_none() && video_url.is_none() {
        return None;
    }

    let subreddit = subreddit_from_reddit_url(orig_url).unwrap_or_else(|| "Reddit".into());
    Some(RedditPostMeta {
        url: orig_url.to_string(),
        subreddit,
        author: String::new(),
        title,
        description,
        thumbnail_url,
        video_url,
        video_width,
        video_height,
    })
}

fn vxreddit_url_for(orig_url: &str) -> Option<String> {
    let trimmed = orig_url.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let slash = rest.find('/')?;
    let path = &rest[slash..];
    Some(format!("https://vxreddit.com{path}"))
}

fn fetch_reddit_meta_blocking(orig_url: &str) -> Option<RedditPostMeta> {
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(8))
        .build();

    let mut meta: Option<RedditPostMeta> = None;

    if let Some(vx_url) = vxreddit_url_for(orig_url) {
        if let Ok(resp) = agent
            .get(&vx_url)
            .set("User-Agent", "Discordbot/2.0 (+https://discordapp.com)")
            .call()
        {
            if let Ok(html) = resp.into_string() {
                meta = parse_vxreddit_og_html(orig_url, &html);
            }
        }
    }

    // Supplement author/title from official Reddit oEmbed (always lightweight JSON)
    let encoded: String = orig_url
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    let oembed_url = format!("https://www.reddit.com/oembed?url={encoded}");
    if let Ok(resp) = agent
        .get(&oembed_url)
        .set("User-Agent", "FormaTawks/1.0")
        .call()
    {
        if let Ok(val) = resp.into_json::<serde_json::Value>() {
            let author = val
                .get("author_name")
                .and_then(|v| v.as_str())
                .map(|s| format!("u/{}", s.trim()))
                .unwrap_or_default();
            let title = val
                .get("title")
                .and_then(|v| v.as_str())
                .map(unescape_html_basic)
                .unwrap_or_default();
            match &mut meta {
                Some(m) => {
                    if m.author.is_empty() && !author.is_empty() {
                        m.author = author;
                    }
                    if m.title.is_empty() && !title.is_empty() {
                        m.title = title;
                    }
                }
                None if !title.is_empty() => {
                    meta = Some(RedditPostMeta {
                        url: orig_url.to_string(),
                        subreddit: subreddit_from_reddit_url(orig_url)
                            .unwrap_or_else(|| "Reddit".into()),
                        author,
                        title,
                        description: String::new(),
                        thumbnail_url: None,
                        video_url: None,
                        video_width: None,
                        video_height: None,
                    });
                }
                None => {}
            }
        }
    }

    meta
}

/// Checks the in-memory Reddit embed cache; on miss (outside unit tests), spawns a background
/// fetch and invokes `on_ready` on the UI thread once resolved.
pub fn peek_or_fetch_reddit_meta(
    url: &str,
    on_ready: impl Fn() + Send + Sync + 'static,
) -> Option<RedditPostMeta> {
    if !is_reddit_post_url(url) {
        return None;
    }
    let key = canonical_embed_url(url);
    let cache = REDDIT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let should_fetch = {
        let Ok(mut map) = cache.lock() else {
            return None;
        };
        match map.get(&key) {
            Some(RedditCacheEntry::Ready(meta)) => return Some(meta.clone()),
            Some(RedditCacheEntry::Pending | RedditCacheEntry::Failed) => false,
            None => {
                if cfg!(test) {
                    false
                } else {
                    map.insert(key.clone(), RedditCacheEntry::Pending);
                    true
                }
            }
        }
    };

    if should_fetch {
        let url_owned = url.to_string();
        forma_core::spawn_bg(move || {
            let res = fetch_reddit_meta_blocking(&url_owned);
            let cache = REDDIT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
            if let Ok(mut map) = cache.lock() {
                match res {
                    Some(meta) => {
                        map.insert(key, RedditCacheEntry::Ready(meta));
                    }
                    None => {
                        map.insert(key, RedditCacheEntry::Failed);
                    }
                }
            }
            forma_core::post_ui_task(move || {
                on_ready();
            });
        });
    }
    None
}

#[cfg(test)]
pub fn seed_reddit_meta_for_test(url: &str, meta: RedditPostMeta) {
    let key = canonical_embed_url(url);
    let cache = REDDIT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut map) = cache.lock() {
        map.insert(key, RedditCacheEntry::Ready(meta));
    }
}

pub fn compute_video_box(
    src_w: Option<u32>,
    src_h: Option<u32>,
    max_w: f32,
    max_h: f32,
) -> (u32, u32) {
    let (sw, sh) = match (src_w, src_h) {
        (Some(w), Some(h)) if w > 0 && h > 0 => (w as f32, h as f32),
        _ => (16.0, 9.0),
    };
    let scale = (max_w / sw).min(max_h / sh);
    let w = (sw * scale).round().clamp(160.0, max_w) as u32;
    let h = (sh * scale).round().clamp(120.0, max_h) as u32;
    // Keep even pixel dimensions for ffmpeg scaling
    ((w & !1).max(160), (h & !1).max(120))
}

fn find_ffmpeg_binary() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        for p in [
            "/opt/homebrew/bin/ffmpeg",
            "/usr/local/bin/ffmpeg",
            "/opt/local/bin/ffmpeg",
        ] {
            if std::path::Path::new(p).exists() {
                return Some(p.to_string());
            }
        }
    }
    if Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    {
        return Some("ffmpeg".to_string());
    }
    None
}

fn find_ffprobe_binary() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        for p in [
            "/opt/homebrew/bin/ffprobe",
            "/usr/local/bin/ffprobe",
            "/opt/local/bin/ffprobe",
        ] {
            if std::path::Path::new(p).exists() {
                return Some(p.to_string());
            }
        }
    }
    if Command::new("ffprobe")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    {
        return Some("ffprobe".to_string());
    }
    None
}

fn probe_duration_secs(cache_key: &str, source_path: &str) -> Option<f32> {
    let cache = DURATION_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(&d) = map.get(cache_key) {
            return Some(d);
        }
    }
    let ffprobe = find_ffprobe_binary()?;
    let out = Command::new(&ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            source_path,
        ])
        .output()
        .ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    let secs = txt.trim().parse::<f32>().ok()?;
    if secs.is_finite() && secs > 0.1 {
        if let Ok(mut map) = cache.lock() {
            map.insert(cache_key.to_string(), secs);
        }
        Some(secs)
    } else {
        None
    }
}

pub fn seek_fraction_to_secs(fraction: f32, duration_secs: f32) -> f32 {
    if !duration_secs.is_finite() || duration_secs <= 0.0 {
        return 0.0;
    }
    (fraction.clamp(0.0, 1.0) * duration_secs).clamp(0.0, (duration_secs - 0.1).max(0.0))
}

fn cached_video_path(url: &str) -> PathBuf {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let dir = std::env::temp_dir().join("tawks-video-cache");
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("vid-{h:016x}.mp4"))
}

fn download_video_to_cache(url: &str) -> Option<PathBuf> {
    let dst = cached_video_path(url);
    if dst
        .metadata()
        .map(|m| m.len() > 1024)
        .unwrap_or(false)
    {
        return Some(dst);
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(30))
        .build();
    let resp = agent
        .get(url)
        .set("User-Agent", "FormaTawks/1.0")
        .call()
        .ok()?;
    let tmp = dst.with_extension("mp4.part");
    let mut reader = resp.into_reader().take(80 * 1024 * 1024);
    let mut file = std::fs::File::create(&tmp).ok()?;
    std::io::copy(&mut reader, &mut file).ok()?;
    drop(file);
    if tmp.metadata().map(|m| m.len() > 1024).unwrap_or(false) {
        let _ = std::fs::rename(&tmp, &dst);
        Some(dst)
    } else {
        let _ = std::fs::remove_file(&tmp);
        None
    }
}

pub fn stop_active_inline_video() {
    ACTIVE_PLAY_GEN.fetch_add(1, Ordering::SeqCst);
    crate::sounds::remove_remote_audio("inline-video");
}

fn start_inline_video_playback(
    video_url: String,
    canvas_key: String,
    width: u32,
    height: u32,
    seek_secs: f32,
    on_status: Arc<dyn Fn(String, bool) + Send + Sync>,
    on_progress: Arc<dyn Fn(f32, f32) + Send + Sync>,
) {
    let Some(ffmpeg) = find_ffmpeg_binary() else {
        on_status("Opening in browser...".into(), false);
        crate::activity_webview::open_external_url(&video_url);
        return;
    };

    let gen = ACTIVE_PLAY_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    crate::sounds::remove_remote_audio("inline-video");
    on_status("Loading video...".into(), true);
    let start_offset = seek_secs.max(0.0);

    std::thread::spawn(move || {
        // Download once to local temp cache so video + audio decode in lockstep with zero drift.
        let source_arg = match download_video_to_cache(&video_url) {
            Some(path) => path.to_string_lossy().to_string(),
            None => video_url.clone(),
        };
        if ACTIVE_PLAY_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        let duration_secs = probe_duration_secs(&video_url, &source_arg).unwrap_or(0.0);
        let clamped_start = if duration_secs > 0.2 {
            start_offset.min((duration_secs - 0.1).max(0.0))
        } else {
            start_offset
        };
        on_progress(clamped_start, duration_secs);
        on_status("Playing".into(), true);

        let ss_arg = format!("{clamped_start:.3}");

        // Spawn audio decoder in parallel (48kHz stereo f32le into Forma's media mixer)
        let audio_src = source_arg.clone();
        let audio_ff = ffmpeg.clone();
        let audio_ss = ss_arg.clone();
        std::thread::spawn(move || {
            let mut cmd = Command::new(&audio_ff);
            cmd.args(["-re", "-nostdin", "-loglevel", "error"]);
            if clamped_start > 0.01 {
                cmd.args(["-ss", &audio_ss]);
            }
            let Ok(mut child) = cmd
                .args([
                    "-i",
                    &audio_src,
                    "-vn",
                    "-ac",
                    "2",
                    "-ar",
                    "48000",
                    "-f",
                    "f32le",
                    "-",
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            else {
                return;
            };
            if let Some(mut stdout) = child.stdout.take() {
                // 20ms stereo chunks at 48kHz = 960 stereo frames = 7680 bytes
                let mut buf = vec![0u8; 960 * 2 * 4];
                let mut pairs = Vec::with_capacity(960);
                while ACTIVE_PLAY_GEN.load(Ordering::SeqCst) == gen {
                    if stdout.read_exact(&mut buf).is_err() {
                        break;
                    }
                    if ACTIVE_PLAY_MUTED.load(Ordering::Relaxed) {
                        continue;
                    }
                    pairs.clear();
                    for chunk in buf.chunks_exact(8) {
                        let l = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                        let r = f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
                        pairs.push((l, r));
                    }
                    crate::sounds::push_remote_audio_stereo(
                        "inline-video",
                        crate::sounds::RemoteTrackKind::Media,
                        &pairs,
                    );
                }
            }
            kill_child(&mut child);
            if ACTIVE_PLAY_GEN.load(Ordering::SeqCst) == gen {
                crate::sounds::remove_remote_audio("inline-video");
            }
        });

        // Video decoder: 30fps RGBA frames scaled cleanly to exact box dimensions
        let scale_filter = format!(
            "scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:black"
        );
        let mut vcmd = Command::new(&ffmpeg);
        vcmd.args(["-re", "-nostdin", "-loglevel", "error"]);
        if clamped_start > 0.01 {
            vcmd.args(["-ss", &ss_arg]);
        }
        let Ok(mut child) = vcmd
            .args([
                "-i",
                &source_arg,
                "-an",
                "-vf",
                &scale_filter,
                "-r",
                "30",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            on_status("Unable to decode video".into(), false);
            return;
        };

        let frame_bytes = (width as usize) * (height as usize) * 4;
        if let Some(mut stdout) = child.stdout.take() {
            let mut frame = vec![0u8; frame_bytes];
            let mut frame_idx: u64 = 0;
            while ACTIVE_PLAY_GEN.load(Ordering::SeqCst) == gen {
                if stdout.read_exact(&mut frame).is_err() {
                    break;
                }
                forma_core::update_canvas_rgba(&canvas_key, width, height, frame.clone());
                frame_idx += 1;
                if frame_idx % 3 == 0 {
                    let cur = clamped_start + (frame_idx as f32 / 30.0);
                    let eff_dur = duration_secs.max(cur);
                    on_progress(cur, eff_dur);
                }
            }
        }
        kill_child(&mut child);
        if ACTIVE_PLAY_GEN.load(Ordering::SeqCst) == gen {
            crate::sounds::remove_remote_audio("inline-video");
            on_progress(0.0, duration_secs);
            on_status(String::new(), false);
        }
    });
}

fn kill_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn ensure_video_player_styles() {
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "vp::wrap",
                    base: StylePatch {
                        w: Some(Size::Fit),
                        gap: Some(6.0),
                        pad: Some(Edges::trbl(4.0, 0.0, 2.0, 0.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::stage",
                    base: StylePatch {
                        radius: Some(Corners::all(10.0)),
                        bg: Some(Color::rgb(8, 8, 10)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 22)),
                        overflow: Some(Overflow::Clip),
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
                    class: "vp::poster",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::play_scrim",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        bg: Some(Color::rgba(0, 0, 0, 72)),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(0, 0, 0, 44)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::play_btn",
                    base: StylePatch {
                        w: Some(Size::Px(54.0)),
                        h: Some(Size::Px(54.0)),
                        radius: Some(Corners::all(27.0)),
                        bg: Some(Color::rgba(14, 14, 18, 220)),
                        border_width: Some(1.5),
                        border_color: Some(Color::rgba(255, 255, 255, 90)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: forma_core::resolve_token("tawks.primary"),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::play_ico",
                    base: StylePatch {
                        w: Some(Size::Px(22.0)),
                        h: Some(Size::Px(22.0)),
                        color: Some(Color::rgb(255, 255, 255)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::controls",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::all(4.0)),
                        gap: Some(6.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(20, 20, 24)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 16)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Between),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::ctrl_left",
                    base: StylePatch {
                        gap: Some(4.0),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::ctrl_btn",
                    base: StylePatch {
                        pad: Some(Edges::all(6.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(255, 255, 255, 14)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 28)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::ctrl_ico",
                    base: StylePatch {
                        w: Some(Size::Px(14.0)),
                        h: Some(Size::Px(14.0)),
                        color: Some(Color::rgb(235, 235, 242)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::seek_hit",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(22.0)),
                        pad: Some(Edges::xy(0.0, 2.0)),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::seek_track",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(5.0)),
                        radius: Some(Corners::all(3.0)),
                        bg: Some(Color::rgba(255, 255, 255, 38)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 58)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "vp::seek_fill",
                    base: StylePatch {
                        w: Some(Size::Pct(0.0)),
                        h: Some(Size::Fill),
                        radius: Some(Corners::all(3.0)),
                        bg: forma_core::resolve_token("tawks.primary"),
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

/// Mounts an inline video player (poster + play overlay -> live GPU Canvas + audio playback)
/// inside `parent`. Used for Reddit videos and chat video attachments.
pub fn mount_inline_video(
    parent: NodeId,
    video_url: String,
    poster_url: Option<String>,
    external_url: String,
    src_w: Option<u32>,
    src_h: Option<u32>,
) {
    ensure_video_player_styles();
    let (box_w, box_h) = compute_video_box(src_w, src_h, 372.0, 380.0);
    let mut h: u64 = 0xcbf29ce484222325;
    for b in video_url.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let canvas_key = format!("inline-video-{h:016x}");

    let wrap = el_col();
    let stage_slot = el_col();
    with_ui(|ui| {
        ui.add_class(wrap, "vp::wrap");
        ui.set_w_px(wrap, box_w as f32);
        ui.append_child(wrap, stage_slot);
        ui.append_child(parent, wrap);
    });

    let playing = create_signal(false);
    let popped_out = create_signal(false);
    let status_sig = create_signal(String::new());
    let muted_sig = create_signal(ACTIVE_PLAY_MUTED.load(Ordering::Relaxed));
    let pos_secs_shared = Arc::new(Mutex::new((0.0f32, 0.0f32)));
    let seek_fill_node: std::rc::Rc<std::cell::RefCell<Option<NodeId>>> =
        std::rc::Rc::new(std::cell::RefCell::new(None));
    let scrubbing: std::rc::Rc<std::cell::Cell<bool>> = std::rc::Rc::new(std::cell::Cell::new(false));
    let scrub_frac: std::rc::Rc<std::cell::Cell<f32>> = std::rc::Rc::new(std::cell::Cell::new(0.0));

    let c_key_cleanup = canvas_key.clone();
    on_cleanup(move || {
        if forma_core::is_pip_window_open() && forma_core::pip_window_config().0 == c_key_cleanup {
            forma_core::close_pip_window();
        }
        stop_active_inline_video();
    });

    let v_url = video_url.clone();
    let p_url = poster_url.clone();
    let ext_url = external_url.clone();
    let c_key = canvas_key.clone();

    create_effect(move || {
        let is_playing = playing.get();
        let is_popped = popped_out.get();
        let is_muted = muted_sig.get_untracked();

        with_ui(|ui| ui.clear_children(stage_slot));

        let stage = el_stack();
        with_ui(|ui| {
            ui.add_class(stage, "vp::stage");
            ui.set_w_px(stage, box_w as f32);
            ui.set_h_px(stage, box_h as f32);
            ui.append_child(stage_slot, stage);
        });

        let start_from: std::rc::Rc<dyn Fn(f32)> = {
            let vu = v_url.clone();
            let ck = c_key.clone();
            let ps = pos_secs_shared.clone();
            std::rc::Rc::new(move |seek_t: f32| {
                playing.set(true);
                let cb: Arc<dyn Fn(String, bool) + Send + Sync> =
                    Arc::new(move |msg: String, still_playing: bool| {
                        forma_core::post_ui_task(move || {
                            if status_sig.try_get().is_some() {
                                if msg.starts_with("Unable") || msg.contains("failed") {
                                    crate::tawks_runtime::toast_error(&msg);
                                }
                                status_sig.set(msg);
                            }
                            if playing.try_get().is_some() && !still_playing {
                                playing.set(false);
                            }
                        });
                    });
                let on_prog: Arc<dyn Fn(f32, f32) + Send + Sync> = {
                    let ps_cb = ps.clone();
                    let ck_cb = ck.clone();
                    Arc::new(move |cur: f32, dur: f32| {
                        if let Ok(mut g) = ps_cb.lock() {
                            *g = (cur, dur);
                        }
                        let pct = if dur > 0.05 {
                            ((cur / dur) * 100.0).clamp(0.0, 100.0)
                        } else {
                            0.0
                        };
                        let ck_for_ui = ck_cb.clone();
                        if forma_core::is_pip_window_open()
                            && forma_core::pip_window_config().0 == ck_cb
                        {
                            let mut st = forma_core::pip_controls_state();
                            st.seek_frac = Some((pct / 100.0).clamp(0.0, 1.0));
                            forma_core::set_pip_controls_state(st);
                        }
                        forma_core::post_ui_task(move || {
                            update_seek_fill_for_key(&ck_for_ui, pct);
                        });
                    })
                };
                start_inline_video_playback(
                    vu.clone(),
                    ck.clone(),
                    box_w,
                    box_h,
                    seek_t,
                    cb,
                    on_prog,
                );
            })
        };

        let trigger_play = {
            let sf = start_from.clone();
            let ps = pos_secs_shared.clone();
            move || {
                let start_t = ps.lock().map(|g| g.0).unwrap_or(0.0);
                sf(start_t);
            }
        };

        if is_popped {
            // Pause/stop main-window rendering while playing in the popout window!
            let scrim = el_row();
            let ret_btn = el_row();
            let ret_ico = el_icon("picture-in-picture-2");
            let ret_txt = forma_core::el_text("Playing in popout · Return");
            let pop_sig_ret = popped_out;
            with_ui(|ui| {
                ui.add_class(scrim, "vp::play_scrim");
                ui.add_class(ret_btn, "vp::ctrl_btn");
                ui.add_class(ret_ico, "vp::ctrl_ico");
                ui.add_class(ret_txt, "vp::status_txt");
                ui.set_on_press(scrim, move || {
                    forma_core::close_pip_window();
                    pop_sig_ret.set(false);
                });
                ui.append_child(ret_btn, ret_ico);
                ui.append_child(ret_btn, ret_txt);
                ui.append_child(scrim, ret_btn);
                ui.append_child(stage, scrim);
            });
        } else if is_playing {
            let canvas = el_canvas(c_key.clone(), box_w, box_h);
            with_ui(|ui| {
                ui.set_w_px(canvas, box_w as f32);
                ui.set_h_px(canvas, box_h as f32);
                ui.set_on_press(canvas, move || {
                    stop_active_inline_video();
                    playing.set(false);
                    status_sig.set(String::new());
                });
                ui.append_child(stage, canvas);
            });
        } else {
            if let Some(poster) = &p_url {
                let img = el_image(poster.clone());
                with_ui(|ui| {
                    ui.add_class(img, "vp::poster");
                    ui.set_w_px(img, box_w as f32);
                    ui.set_h_px(img, box_h as f32);
                    ui.append_child(stage, img);
                });
            }
            let scrim = el_row();
            let pbtn = el_row();
            let pico = el_icon("play");
            let on_play = trigger_play.clone();
            with_ui(|ui| {
                ui.add_class(scrim, "vp::play_scrim");
                ui.add_class(pbtn, "vp::play_btn");
                ui.add_class(pico, "vp::play_ico");
                ui.set_on_press(scrim, on_play);
                ui.append_child(pbtn, pico);
                ui.append_child(scrim, pbtn);
                ui.append_child(stage, scrim);
            });
        }

        // Compact icon-only control bar + interactive seek bar below video frame
        let bar = el_row();
        let left = el_row();
        let play_ctrl = el_row();
        let play_ico = el_icon(if is_playing { "square" } else { "play" });
        let mute_btn = el_row();
        let mute_ico = el_icon(if is_muted { "volume-x" } else { "volume-2" });
        let seek_hit = el_row();
        let seek_track = el_row();
        let seek_fill = el_row();
        let pop_btn = el_row();
        let pop_ico = el_icon("picture-in-picture-2");
        let open_btn = el_row();
        let open_ico = el_icon("external-link");
        let open_target = if !ext_url.is_empty() {
            ext_url.clone()
        } else {
            v_url.clone()
        };

        let init_pct = pos_secs_shared
            .lock()
            .ok()
            .map(|g| {
                if g.1 > 0.05 {
                    ((g.0 / g.1) * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                }
            })
            .unwrap_or(0.0);
        *seek_fill_node.borrow_mut() = Some(seek_fill);
        register_seek_fill_node(&c_key, seek_fill);

        let scr_ptr = scrubbing.clone();
        let frac_ptr = scrub_frac.clone();
        let sf_seek = start_from.clone();
        let ps_seek = pos_secs_shared.clone();
        let vu_seek = v_url.clone();

        with_ui(|ui| {
            ui.add_class(bar, "vp::controls");
            ui.add_class(left, "vp::ctrl_left");
            ui.add_class(play_ctrl, "vp::ctrl_btn");
            ui.add_class(play_ico, "vp::ctrl_ico");
            ui.add_class(mute_btn, "vp::ctrl_btn");
            ui.add_class(mute_ico, "vp::ctrl_ico");
            ui.add_class(seek_hit, "vp::seek_hit");
            ui.add_class(seek_track, "vp::seek_track");
            ui.add_class(seek_fill, "vp::seek_fill");
            ui.set_w_pct(seek_fill, init_pct);
            ui.add_class(pop_btn, "vp::ctrl_btn");
            ui.add_class(pop_ico, "vp::ctrl_ico");
            ui.add_class(open_btn, "vp::ctrl_btn");
            ui.add_class(open_ico, "vp::ctrl_ico");

            ui.set_on_pointer(seek_hit, move |kind, lx, _ly| {
                let track_w = with_ui(|u| {
                    u.nodes
                        .get(seek_track)
                        .map(|n| n.rect.w)
                        .unwrap_or(1.0)
                        .max(1.0)
                });
                let frac = (lx / track_w).clamp(0.0, 1.0);
                match kind {
                    forma_core::PointerEventKind::Down => {
                        scr_ptr.set(true);
                        frac_ptr.set(frac);
                        with_ui(|u| u.set_w_pct(seek_fill, frac * 100.0));
                    }
                    forma_core::PointerEventKind::Move => {
                        if scr_ptr.get() {
                            frac_ptr.set(frac);
                            with_ui(|u| u.set_w_pct(seek_fill, frac * 100.0));
                        }
                    }
                    forma_core::PointerEventKind::Up => {
                        scr_ptr.set(false);
                        let f = frac;
                        frac_ptr.set(f);
                        with_ui(|u| u.set_w_pct(seek_fill, f * 100.0));
                        let cached_dur = ps_seek.lock().ok().map(|g| g.1).unwrap_or(0.0);
                        let dur = if cached_dur > 0.1 {
                            cached_dur
                        } else {
                            let local = cached_video_path(&vu_seek);
                            if local.exists() {
                                probe_duration_secs(&vu_seek, &local.to_string_lossy())
                                    .unwrap_or(0.0)
                            } else {
                                0.0
                            }
                        };
                        let target_secs = seek_fraction_to_secs(f, dur);
                        if let Ok(mut g) = ps_seek.lock() {
                            g.0 = target_secs;
                            if dur > 0.1 {
                                g.1 = dur;
                            }
                        }
                        sf_seek(target_secs);
                    }
                }
            });

            if is_playing {
                ui.set_on_press(play_ctrl, move || {
                    stop_active_inline_video();
                    playing.set(false);
                    status_sig.set(String::new());
                });
            } else {
                ui.set_on_press(play_ctrl, trigger_play.clone());
            }
            ui.set_on_press(mute_btn, move || {
                let next = !ACTIVE_PLAY_MUTED.load(Ordering::Relaxed);
                ACTIVE_PLAY_MUTED.store(next, Ordering::Relaxed);
                muted_sig.set(next);
                with_ui(|u| {
                    u.clear_children(mute_btn);
                    let new_ico = el_icon(if next { "volume-x" } else { "volume-2" });
                    u.add_class(new_ico, "vp::ctrl_ico");
                    u.append_child(mute_btn, new_ico);
                });
            });
            let c_key_pop = c_key.clone();
            let pop_sig = popped_out;
            let play_sig_pop = playing;
            let mute_sig_pop = muted_sig;
            let trigger_for_pop = trigger_play.clone();
            let ps_for_pop = pos_secs_shared.clone();
            let sf_for_pop = start_from.clone();
            register_pip_callbacks(
                &c_key,
                PipVideoCallbacks {
                    start_from: sf_for_pop,
                    playing: play_sig_pop,
                    muted: mute_sig_pop,
                    popped: pop_sig,
                },
            );
            let open_target_pop = open_target.clone();
            let vu_for_pop = v_url.clone();
            ui.set_on_press(pop_btn, move || {
                if pop_sig.get_untracked() {
                    forma_core::close_pip_window();
                    pop_sig.set(false);
                    return;
                }
                if !play_sig_pop.get_untracked() {
                    trigger_for_pop();
                }
                pop_sig.set(true);
                let ck_close = c_key_pop.clone();
                forma_core::set_pip_state_listener(move |open| {
                    if !open {
                        let ck = ck_close.clone();
                        forma_core::post_ui_task(move || {
                            with_pip_callbacks(&ck, |cb| {
                                if cb.popped.try_get().is_some() {
                                    cb.popped.set(false);
                                }
                            });
                        });
                    }
                });
                let ck_act = c_key_pop.clone();
                let ps_act = ps_for_pop.clone();
                let vu_act = vu_for_pop.clone();
                let ext_act = open_target_pop.clone();
                forma_core::set_pip_action_handler(move |action| {
                    let ck = ck_act.clone();
                    match action {
                        forma_core::PipControlAction::PlayPause => {
                            let cur_playing = forma_core::pip_controls_state().is_playing;
                            if cur_playing {
                                stop_active_inline_video();
                                let mut st = forma_core::pip_controls_state();
                                st.is_playing = false;
                                forma_core::set_pip_controls_state(st);
                                forma_core::post_ui_task(move || {
                                    with_pip_callbacks(&ck, |cb| {
                                        if cb.playing.try_get().is_some() {
                                            cb.playing.set(false);
                                        }
                                    });
                                });
                            } else {
                                let t = ps_act.lock().map(|g| g.0).unwrap_or(0.0);
                                let mut st = forma_core::pip_controls_state();
                                st.is_playing = true;
                                forma_core::set_pip_controls_state(st);
                                forma_core::post_ui_task(move || {
                                    with_pip_callbacks(&ck, |cb| {
                                        (cb.start_from)(t);
                                    });
                                });
                            }
                        }
                        forma_core::PipControlAction::MuteToggle => {
                            let next = !ACTIVE_PLAY_MUTED.load(Ordering::Relaxed);
                            ACTIVE_PLAY_MUTED.store(next, Ordering::Relaxed);
                            let mut st = forma_core::pip_controls_state();
                            st.is_muted = next;
                            st.volume = if next { 0.0 } else { 1.0 };
                            forma_core::set_pip_controls_state(st);
                            forma_core::post_ui_task(move || {
                                with_pip_callbacks(&ck, |cb| {
                                    if cb.muted.try_get().is_some() {
                                        cb.muted.set(next);
                                    }
                                });
                            });
                        }
                        forma_core::PipControlAction::SetVolume(v) => {
                            let muted = v <= 0.01;
                            ACTIVE_PLAY_MUTED.store(muted, Ordering::Relaxed);
                            let mut st = forma_core::pip_controls_state();
                            st.is_muted = muted;
                            st.volume = v.clamp(0.0, 1.0);
                            forma_core::set_pip_controls_state(st);
                        }
                        forma_core::PipControlAction::Seek(frac) => {
                            let f = frac.clamp(0.0, 1.0);
                            let cached_dur = ps_act.lock().ok().map(|g| g.1).unwrap_or(0.0);
                            let dur = if cached_dur > 0.1 {
                                cached_dur
                            } else {
                                let local = cached_video_path(&vu_act);
                                if local.exists() {
                                    probe_duration_secs(&vu_act, &local.to_string_lossy())
                                        .unwrap_or(0.0)
                                } else {
                                    0.0
                                }
                            };
                            let target_secs = seek_fraction_to_secs(f, dur);
                            if let Ok(mut g) = ps_act.lock() {
                                g.0 = target_secs;
                                if dur > 0.1 {
                                    g.1 = dur;
                                }
                            }
                            let mut st = forma_core::pip_controls_state();
                            st.is_playing = true;
                            st.seek_frac = Some(f);
                            forma_core::set_pip_controls_state(st);
                            forma_core::post_ui_task(move || {
                                update_seek_fill_for_key(&ck, f * 100.0);
                                with_pip_callbacks(&ck, |cb| {
                                    (cb.start_from)(target_secs);
                                });
                            });
                        }
                        forma_core::PipControlAction::OpenSource => {
                            stop_active_inline_video();
                            forma_core::close_pip_window();
                            crate::activity_webview::open_external_url(&ext_act);
                            forma_core::post_ui_task(move || {
                                with_pip_callbacks(&ck, |cb| {
                                    if cb.playing.try_get().is_some() {
                                        cb.playing.set(false);
                                    }
                                    if cb.popped.try_get().is_some() {
                                        cb.popped.set(false);
                                    }
                                });
                            });
                        }
                        forma_core::PipControlAction::ReturnToMain => {
                            forma_core::post_ui_task(move || {
                                with_pip_callbacks(&ck, |cb| {
                                    if cb.popped.try_get().is_some() {
                                        cb.popped.set(false);
                                    }
                                });
                            });
                        }
                        _ => {}
                    }
                });
                let is_m = ACTIVE_PLAY_MUTED.load(Ordering::Relaxed);
                let cur_frac = ps_for_pop
                    .lock()
                    .ok()
                    .map(|g| if g.1 > 0.05 { (g.0 / g.1).clamp(0.0, 1.0) } else { 0.0 })
                    .unwrap_or(0.0);
                forma_core::set_pip_controls_state(forma_core::PipControlsState {
                    is_playing: true,
                    is_muted: is_m,
                    volume: if is_m { 0.0 } else { 1.0 },
                    can_step: false,
                    label: "Video Popout".into(),
                    source_kind: "inline".into(),
                    has_remote: false,
                    opposite_side_label: None,
                    sub_label: String::new(),
                    seek_frac: Some(cur_frac),
                    stats_rows: Vec::new(),
                });
                forma_core::open_pip_window(c_key_pop.clone(), "Tawks · Video Popout");
            });
            ui.set_on_press(open_btn, move || {
                // Stop/pause inline playback in main window when opening externally
                stop_active_inline_video();
                playing.set(false);
                crate::activity_webview::open_external_url(&open_target);
            });

            ui.append_child(play_ctrl, play_ico);
            ui.append_child(mute_btn, mute_ico);
            ui.append_child(left, play_ctrl);
            ui.append_child(left, mute_btn);
            ui.append_child(seek_track, seek_fill);
            ui.append_child(seek_hit, seek_track);
            ui.append_child(pop_btn, pop_ico);
            ui.append_child(open_btn, open_ico);
            ui.append_child(bar, left);
            ui.append_child(bar, seek_hit);
            ui.append_child(bar, pop_btn);
            ui.append_child(bar, open_btn);
            ui.append_child(stage_slot, bar);
        });
    });
}

struct PipVideoCallbacks {
    start_from: std::rc::Rc<dyn Fn(f32)>,
    playing: forma_core::Signal<bool>,
    muted: forma_core::Signal<bool>,
    popped: forma_core::Signal<bool>,
}

thread_local! {
    static SEEK_FILL_NODES: std::cell::RefCell<HashMap<String, NodeId>> =
        std::cell::RefCell::new(HashMap::new());
    static PIP_VIDEO_CBS: std::cell::RefCell<HashMap<String, PipVideoCallbacks>> =
        std::cell::RefCell::new(HashMap::new());
}

fn register_pip_callbacks(key: &str, cbs: PipVideoCallbacks) {
    PIP_VIDEO_CBS.with(|m| {
        m.borrow_mut().insert(key.to_string(), cbs);
    });
}

fn with_pip_callbacks(key: &str, f: impl FnOnce(&PipVideoCallbacks)) {
    PIP_VIDEO_CBS.with(|m| {
        if let Some(cb) = m.borrow().get(key) {
            f(cb);
        }
    });
}

fn register_seek_fill_node(key: &str, id: NodeId) {
    SEEK_FILL_NODES.with(|m| {
        m.borrow_mut().insert(key.to_string(), id);
    });
}

fn update_seek_fill_for_key(key: &str, pct: f32) {
    let node_opt = SEEK_FILL_NODES.with(|m| m.borrow().get(key).copied());
    if let Some(id) = node_opt {
        with_ui(|ui| {
            if ui.nodes.contains_key(id) {
                ui.set_w_pct(id, pct.clamp(0.0, 100.0));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reddit_url_and_vxreddit_video_metadata() {
        let url = "https://www.reddit.com/r/singularity/comments/1yjf9oq/gpt_63_astra_figures_out_what_the_user_was_typing/";
        assert!(is_reddit_post_url(url));
        assert_eq!(
            subreddit_from_reddit_url(url).as_deref(),
            Some("r/singularity")
        );

        let html = r#"
            <meta property="og:title" content="GPT 6.3 Astra figures out what the use&#x27;r was typing" />
            <meta property="og:video:secure_url" content="https://vxreddit.com/redditvideo.mp4?video_url=https%3A%2F%2Fv.redd.it%2Frwxobul1e77i1%2FCMAF_720.m3u8&amp;audio_url=https%3A%2F%2Fv.redd.it%2Frwxobul1e77i1%2FCMAF_AUDIO_128.m3u8" />
            <meta property="og:video:width" content="720" />
            <meta property="og:video:height" content="1280" />
            <meta property="og:image" content="https://external-preview.redd.it/thumb.png?format=pjpg&amp;auto=webp" />
        "#;
        let meta = parse_vxreddit_og_html(url, html).expect("vxreddit html should parse");
        assert_eq!(meta.subreddit, "r/singularity");
        assert!(meta.title.contains("GPT 6.3 Astra"));
        assert_eq!(meta.video_width, Some(720));
        assert_eq!(meta.video_height, Some(1280));
        assert!(meta
            .video_url
            .as_deref()
            .unwrap()
            .contains("vxreddit.com/redditvideo.mp4?video_url="));
        assert!(meta
            .video_url
            .as_deref()
            .unwrap()
            .contains("&audio_url="));
        assert_eq!(
            meta.thumbnail_url.as_deref(),
            Some("https://external-preview.redd.it/thumb.png?format=pjpg&auto=webp")
        );

        // Portrait video box stays tall & proportional (not stretched wide)
        let (bw, bh) = compute_video_box(Some(720), Some(1280), 372.0, 380.0);
        assert!(bw < bh && bh == 380 && bw >= 210);
        // Landscape 16:9 box fills width cleanly
        let (lw, lh) = compute_video_box(Some(1920), Some(1080), 372.0, 380.0);
        assert_eq!(lw, 372);
        assert!((lh as i32 - 210).abs() <= 4);

        // Seek fraction clamps cleanly within duration
        assert!((seek_fraction_to_secs(0.5, 100.0) - 50.0).abs() < 0.01);
        assert_eq!(seek_fraction_to_secs(-0.2, 100.0), 0.0);
        assert!((seek_fraction_to_secs(1.2, 100.0) - 99.9).abs() < 0.01);
        assert_eq!(seek_fraction_to_secs(0.5, 0.0), 0.0);
    }
}
