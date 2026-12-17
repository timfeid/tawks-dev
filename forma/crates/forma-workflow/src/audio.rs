//! Native audio clip playback for workflow `AudioClip` displays (e.g., Earworm).
//! Downloads audio via `ureq` (with in-memory URL cache for instant replays),
//! decodes via `rodio`/Symphonia, and plays out the desktop's active PipeWire/PulseAudio
//! default sink (`pw-play` / `paplay`) with `ffplay` and `rodio` fallback, enforcing
//! exact clip duration limits and pushing smooth playback progress to the UI thread.

use std::collections::HashMap;
use std::io::Cursor;
#[cfg(target_os = "linux")]
use std::io::Write;
#[cfg(target_os = "linux")]
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

static PLAYBACK_GEN: AtomicU64 = AtomicU64::new(0);
static AUDIO_CACHE: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();

/// Stop any currently playing audio clip immediately.
pub fn stop_clip() {
    PLAYBACK_GEN.fetch_add(1, Ordering::SeqCst);
}

fn resolve_audio_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with('/') {
        format!("https://tawks.app{trimmed}")
    } else {
        trimmed.to_string()
    }
}

fn fetch_audio_bytes(url: &str) -> Option<Vec<u8>> {
    let resolved = resolve_audio_url(url);
    if !resolved.starts_with("http://") && !resolved.starts_with("https://") {
        return None;
    }
    let cache = AUDIO_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(hit) = g.get(&resolved) {
            return Some(hit.clone());
        }
    }
    let resp = ureq::get(&resolved)
        .set("User-Agent", "TawksForma/1.0")
        .timeout(Duration::from_secs(8))
        .call()
        .ok()?;
    use std::io::Read;
    let mut buf = Vec::new();
    resp.into_reader()
        .take(12 * 1024 * 1024)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.is_empty() {
        return None;
    }
    if let Ok(mut g) = cache.lock() {
        if g.len() > 16 {
            g.clear();
        }
        g.insert(resolved, buf.clone());
    }
    Some(buf)
}

#[cfg(target_os = "linux")]
fn spawn_linux_pcm_player(sample_rate: u32, channels: u16) -> Option<Child> {
    // PipeWire (`pw-play`) and PulseAudio (`paplay`) route directly to the user's
    // active desktop audio output (USB DAC, headphones, Bluetooth, etc.), unlike
    // ALSA `default` which can hit `null` or HDMI on PipeWire desktops!
    let sr = sample_rate.to_string();
    let ch = channels.to_string();
    if let Ok(child) = Command::new("pw-play")
        .args(["--raw", "--format", "s16", "--rate", &sr, "--channels", &ch, "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        return Some(child);
    }
    if let Ok(child) = Command::new("paplay")
        .args([
            "--raw",
            "--format=s16le",
            &format!("--rate={sr}"),
            &format!("--channels={ch}"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        return Some(child);
    }
    None
}

/// Start playing an audio clip from `url` for up to `limit_secs` seconds.
/// `on_tick(elapsed_secs)` and `on_done()` are posted back to the Forma UI thread.
pub fn play_clip<F, D>(url: String, limit_secs: f64, on_tick: F, on_done: D)
where
    F: Fn(f64) + Send + Sync + 'static,
    D: Fn() + Send + Sync + 'static,
{
    let my_gen = PLAYBACK_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let limit = limit_secs.clamp(0.25, 180.0);
    let on_tick = Arc::new(on_tick);
    let on_done = Arc::new(on_done);

    forma_core::spawn_bg(move || {
        let bytes_opt = fetch_audio_bytes(&url);
        if PLAYBACK_GEN.load(Ordering::SeqCst) != my_gen {
            return;
        }

        // Decode MP3/WAV/OGG/FLAC via rodio/Symphonia and route cleanly to PipeWire/PulseAudio on Linux
        #[cfg(target_os = "linux")]
        let mut played_via_linux = false;
        #[cfg(not(target_os = "linux"))]
        let played_via_linux = false;
        #[cfg(target_os = "linux")]
        if let Some(ref bytes) = bytes_opt {
            use rodio::Source;
            let decoded = rodio::Decoder::new(Cursor::new(bytes.clone()))
                .or_else(|_| rodio::Decoder::new_mp3(Cursor::new(bytes.clone())));
            if let Ok(source) = decoded {
                let sr = source.sample_rate().max(8000);
                let ch = source.channels().max(1);
                if let Some(mut child) = spawn_linux_pcm_player(sr, ch) {
                    played_via_linux = true;
                    let max_samples = ((sr as f64) * (ch as f64) * limit).ceil() as usize;
                    let mut stdin = child.stdin.take();
                    let feeder_gen = my_gen;
                    std::thread::spawn(move || {
                        if let Some(ref mut pipe) = stdin {
                            let mut chunk = Vec::<u8>::with_capacity(8192);
                            for sample in source.take(max_samples) {
                                if PLAYBACK_GEN.load(Ordering::SeqCst) != feeder_gen {
                                    break;
                                }
                                chunk.extend_from_slice(&sample.to_le_bytes());
                                if chunk.len() >= 4096 {
                                    if pipe.write_all(&chunk).is_err() {
                                        break;
                                    }
                                    chunk.clear();
                                }
                            }
                            if !chunk.is_empty() && PLAYBACK_GEN.load(Ordering::SeqCst) == feeder_gen
                            {
                                let _ = pipe.write_all(&chunk);
                            }
                        }
                        drop(stdin);
                    });

                    let started = Instant::now();
                    loop {
                        if PLAYBACK_GEN.load(Ordering::SeqCst) != my_gen {
                            let _ = child.kill();
                            let _ = child.wait();
                            break;
                        }
                        let elapsed = started.elapsed().as_secs_f64();
                        let clamped = elapsed.min(limit);
                        let tick_cb = on_tick.clone();
                        forma_core::post_ui_task(move || {
                            tick_cb(clamped);
                        });
                        if elapsed >= limit {
                            let _ = child.kill();
                            let _ = child.wait();
                            break;
                        }
                        if matches!(child.try_wait(), Ok(Some(_))) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(35));
                    }
                }
            }
        }

        // Cross-platform fallback via rodio OutputStream (macOS / Windows / ALSA-only Linux)
        if !played_via_linux {
            let _stream_guard = if let Some(bytes) = bytes_opt {
                if let Ok((stream, handle)) = rodio::OutputStream::try_default() {
                    if let Ok(sink) = rodio::Sink::try_new(&handle) {
                        let dec = rodio::Decoder::new(Cursor::new(bytes.clone()))
                            .or_else(|_| rodio::Decoder::new_mp3(Cursor::new(bytes)));
                        if let Ok(source) = dec {
                            sink.append(source);
                            sink.play();
                            Some((stream, sink))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };

            let started = Instant::now();
            loop {
                if PLAYBACK_GEN.load(Ordering::SeqCst) != my_gen {
                    break;
                }
                let elapsed = started.elapsed().as_secs_f64();
                let clamped = elapsed.min(limit);
                let tick_cb = on_tick.clone();
                forma_core::post_ui_task(move || {
                    tick_cb(clamped);
                });
                let sink_empty = _stream_guard
                    .as_ref()
                    .is_some_and(|(_, sink)| sink.empty());
                if elapsed >= limit || sink_empty {
                    break;
                }
                std::thread::sleep(Duration::from_millis(35));
            }
            if let Some((_, sink)) = _stream_guard {
                sink.stop();
            }
        }

        let done_cb = on_done.clone();
        forma_core::post_ui_task(move || {
            done_cb();
        });
    });
}
