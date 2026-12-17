//! Real Linux OS screen capture (PipeWire/Wayland portal + X11 x11grab) and V4L2 camera capture.

use super::video::packed_i420_to_rgba_scaled;
use super::{
    camera_frame_cell, notify_ui_subscribers, screen_frame_cell, screen_i420_cell,
    snapshot, CAMERA_CAPTURE_GEN, SCREEN_CAPTURE_GEN, STAGE_H, STAGE_W,
};
use crate::voice;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;


#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const WAYLAND_PORTAL_CAPTURE_PY: &str = r#"
import ctypes, os, sys, signal, subprocess, dbus
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

def set_pdeathsig():
    try:
        ctypes.CDLL('libc.so.6').prctl(1, signal.SIGTERM)
    except Exception:
        pass

source_types = int(sys.argv[1]) if len(sys.argv) > 1 else 3
w = int(sys.argv[2]) if len(sys.argv) > 2 else 1920
h = int(sys.argv[3]) if len(sys.argv) > 3 else 1080
fps = int(sys.argv[4]) if len(sys.argv) > 4 else 30

DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
portal = bus.get_object('org.freedesktop.portal.Desktop', '/org/freedesktop/portal/desktop')
sc = dbus.Interface(portal, 'org.freedesktop.portal.ScreenCast')
sender = bus.get_unique_name()[1:].replace('.', '_')
loop = GLib.MainLoop()
state = {'session': None, 'node_id': None, 'err': False}

def req(token):
    return f'/org/freedesktop/portal/desktop/request/{sender}/{token}'

def on_start(resp, results):
    if resp != 0 or 'streams' not in results or not results['streams']:
        state['err'] = True
        loop.quit()
        return
    state['node_id'] = int(results['streams'][0][0])
    loop.quit()

def on_select(resp, _results):
    if resp != 0:
        state['err'] = True
        loop.quit()
        return
    tok = f'forma_start_{os.getpid()}'
    bus.add_signal_receiver(on_start, 'Response', 'org.freedesktop.portal.Request', 'org.freedesktop.portal.Desktop', req(tok))
    sc.Start(state['session'], '', {'handle_token': tok})

def on_create(resp, results):
    if resp != 0:
        state['err'] = True
        loop.quit()
        return
    state['session'] = results['session_handle']
    tok = f'forma_sel_{os.getpid()}'
    bus.add_signal_receiver(on_select, 'Response', 'org.freedesktop.portal.Request', 'org.freedesktop.portal.Desktop', req(tok))
    sc.SelectSources(state['session'], {
        'handle_token': tok,
        'types': dbus.UInt32(source_types),
        'multiple': dbus.Boolean(False),
        'cursor_mode': dbus.UInt32(2),
    })

tok0 = f'forma_create_{os.getpid()}'
bus.add_signal_receiver(on_create, 'Response', 'org.freedesktop.portal.Request', 'org.freedesktop.portal.Desktop', req(tok0))
sc.CreateSession({'handle_token': tok0, 'session_handle_token': f'forma_sess_{os.getpid()}'})
loop.run()

if state['err'] or state['node_id'] is None:
    sys.exit(1)

pw_fd_obj = sc.OpenPipeWireRemote(state['session'], {})
pw_fd = pw_fd_obj.take()
os.set_inheritable(pw_fd, True)

gst = subprocess.Popen(
    [
        'gst-launch-1.0', '-q',
        'pipewiresrc', f'fd={pw_fd}', f'path={state["node_id"]}', 'do-timestamp=true', 'keepalive-time=500',
        '!', 'videorate',
        '!', f'video/x-raw,framerate={fps}/1',
        '!', 'videoscale', 'method=1',
        '!', 'videoconvert',
        '!', f'video/x-raw,format=I420,width={w},height={h}',
        '!', 'fdsink', 'fd=1',
    ],
    stdout=sys.stdout.buffer,
    stderr=subprocess.DEVNULL,
    pass_fds=(pw_fd,),
    preexec_fn=set_pdeathsig,
)

def cleanup(_sig=None, _frame=None):
    try:
        gst.terminate()
    except Exception:
        pass
    try:
        os.close(pw_fd)
    except Exception:
        pass
    sys.exit(0)

signal.signal(signal.SIGTERM, cleanup)
signal.signal(signal.SIGINT, cleanup)
rc = gst.wait()
try:
    os.close(pw_fd)
except Exception:
    pass
sys.exit(rc)
"#;

pub(super) fn desired_screen_dims() -> (u32, u32, u32) {
    let vs = voice::load_settings();
    let cur = snapshot();
    if cur.studio_open || cur.go_live {
        let (w, h) = if cur.studio_res == "720p" {
            (1280, 720)
        } else {
            (1920, 1080)
        };
        return (w, h, cur.studio_fps.clamp(24, 60));
    }
    match vs.screen_quality.as_str() {
        "720p30" => (1280, 720, 30),
        "source" => (1920, 1080, 60),
        _ => (1920, 1080, 30),
    }
}

fn build_capture_command(
    is_screen: bool,
    source_types: u32,
    cap_w: u32,
    cap_h: u32,
    cap_fps: u32,
) -> std::process::Command {
    use std::process::Command;

    #[cfg(target_os = "macos")]
    {
        let _ = source_types;
        let mut c = Command::new("ffmpeg");
        if is_screen {
            // macOS AVFoundation screen capture (device index resolved by ffmpeg/avfoundation)
            let screen_in = std::env::var("FORMA_MACOS_SCREEN_DEVICE")
                .unwrap_or_else(|_| "Capture screen 0:none".into());
            c.args([
                "-loglevel", "error",
                "-f", "avfoundation",
                "-capture_cursor", "1",
                "-framerate", &cap_fps.to_string(),
                "-i", &screen_in,
                "-vf", &format!("scale={cap_w}:{cap_h}"),
                "-f", "rawvideo",
                "-pix_fmt", "yuv420p",
                "-",
            ]);
        } else {
            let cam_in = std::env::var("FORMA_MACOS_CAM_DEVICE")
                .unwrap_or_else(|_| "0:none".into());
            c.args([
                "-loglevel", "error",
                "-f", "avfoundation",
                "-framerate", "30",
                "-video_size", "1280x720",
                "-i", &cam_in,
                "-vf", "scale=640:360,hflip",
                "-f", "rawvideo",
                "-pix_fmt", "rgba",
                "-",
            ]);
        }
        return c;
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = source_types;
        let mut c = Command::new("ffmpeg");
        c.creation_flags(CREATE_NO_WINDOW);
        if is_screen {
            // Prefer DXGI Desktop Duplication (`ddagrab`) when supported by ffmpeg — 5-10x lower
            // CPU than `gdigrab` BitBlt and captures hardware-accelerated games smoothly.
            static HAS_DDAGRAB: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let use_ddagrab = *HAS_DDAGRAB.get_or_init(|| {
                Command::new("ffmpeg")
                    .creation_flags(CREATE_NO_WINDOW)
                    .args(["-hide_banner", "-filters"])
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::null())
                    .output()
                    .ok()
                    .and_then(|o| String::from_utf8(o.stdout).ok())
                    .is_some_and(|s| s.contains("ddagrab"))
            });
            if use_ddagrab {
                c.args([
                    "-loglevel", "error",
                    "-filter_complex",
                    &format!(
                        "ddagrab=framerate={cap_fps}:draw_mouse=1,hwdownload,format=bgra,scale={cap_w}:{cap_h}:flags=fast_bilinear,format=yuv420p"
                    ),
                    "-f", "rawvideo",
                    "-pix_fmt", "yuv420p",
                    "-",
                ]);
            } else {
                c.args([
                    "-loglevel", "error",
                    "-f", "gdigrab",
                    "-framerate", &cap_fps.to_string(),
                    "-i", "desktop",
                    "-vf", &format!("scale={cap_w}:{cap_h}:flags=fast_bilinear"),
                    "-f", "rawvideo",
                    "-pix_fmt", "yuv420p",
                    "-",
                ]);
            }
        } else {
            let cam_in = std::env::var("FORMA_WINDOWS_CAM_DEVICE")
                .unwrap_or_else(|_| "video=Integrated Camera".into());
            c.args([
                "-loglevel", "error",
                "-f", "dshow",
                "-framerate", "30",
                "-video_size", "1280x720",
                "-i", &cam_in,
                "-vf", "scale=640:360:flags=fast_bilinear,hflip",
                "-f", "rawvideo",
                "-pix_fmt", "rgba",
                "-",
            ]);
        }
        return c;
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE")
                .map(|v| v.eq_ignore_ascii_case("wayland"))
                .unwrap_or(false);

        if is_screen && is_wayland {
            let mut c = Command::new("/usr/bin/python3");
            c.args([
                "-u",
                "-c",
                WAYLAND_PORTAL_CAPTURE_PY,
                &source_types.to_string(),
                &cap_w.to_string(),
                &cap_h.to_string(),
                &cap_fps.to_string(),
            ]);
            c
        } else if is_screen {
            let mut c = Command::new("ffmpeg");
            c.arg("-loglevel").arg("error");
            let disp = std::env::var("DISPLAY").unwrap_or_else(|_| ":0.0".into());
            let res = Command::new("sh")
                .arg("-c")
                .arg("xrandr 2>/dev/null | grep '*' | awk '{print $1}' | head -n 1")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| s.contains('x'))
                .unwrap_or_else(|| "1920x1080".into());
            c.args([
                "-f", "x11grab",
                "-framerate", &cap_fps.to_string(),
                "-video_size", &res,
                "-i", &disp,
                "-vf", &format!("scale={cap_w}:{cap_h}"),
                "-f", "rawvideo",
                "-pix_fmt", "yuv420p",
                "-",
            ]);
            c
        } else {
            let mut c = Command::new("ffmpeg");
            c.args([
                "-loglevel", "error",
                "-f", "v4l2",
                "-framerate", "30",
                "-video_size", "1280x720",
                "-i", "/dev/video0",
                "-vf", "scale=640:360,hflip",
                "-f", "rawvideo",
                "-pix_fmt", "rgba",
                "-",
            ]);
            c
        }
    }
}

fn spawn_capture_process(
    is_screen: bool,
    source_types: u32,
    gen_atomic: &'static AtomicU64,
    cell: &'static Mutex<Option<(u32, u32, Vec<u8>)>>,
) {
    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    let gen = gen_atomic.fetch_add(1, Ordering::SeqCst) + 1;
    let (cap_w, cap_h, cap_fps) = if is_screen {
        desired_screen_dims()
    } else {
        (1280, 720, 30)
    };
    std::thread::spawn(move || {
        use std::io::Read;
        use std::process::Stdio;

        let mut cmd = build_capture_command(is_screen, source_types, cap_w, cap_h, cap_fps);
        cmd.stdout(Stdio::piped()).stderr(Stdio::null());
        let Ok(mut child) = cmd.spawn() else {
            return;
        };
        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            return;
        };

        if is_screen {
            let frame_bytes = (cap_w as usize) * (cap_h as usize) * 3 / 2;
            let mut buf = vec![0u8; frame_bytes];
            let mut preview_tick = 0u32;
            while gen_atomic.load(Ordering::Relaxed) == gen {
                if stdout.read_exact(&mut buf).is_err() {
                    break;
                }
                if let Ok(mut g) = screen_i420_cell().lock() {
                    *g = Some((cap_w, cap_h, buf.clone()));
                }
                // Update local preview RGBA thumbnail at ~15 fps (every 2nd frame) for minimal CPU overhead
                preview_tick = preview_tick.wrapping_add(1);
                if preview_tick % 2 == 1 {
                    let preview_rgba = packed_i420_to_rgba_scaled(&buf, cap_w, cap_h, STAGE_W, STAGE_H);
                    if let Ok(mut g) = cell.lock() {
                        *g = Some((STAGE_W, STAGE_H, preview_rgba));
                    }
                    voice::render_lobby_video_frame();
                }
            }
        } else {
            let frame_bytes = (STAGE_W * STAGE_H * 4) as usize;
            let mut buf = vec![0u8; frame_bytes];
            while gen_atomic.load(Ordering::Relaxed) == gen {
                if stdout.read_exact(&mut buf).is_err() {
                    break;
                }
                if let Ok(mut g) = cell.lock() {
                    *g = Some((STAGE_W, STAGE_H, buf.clone()));
                }
                voice::render_lobby_video_frame();
            }
        }

        let _ = child.kill();
        let _ = child.wait();
        // If capture ended on its own (e.g. user cancelled GNOME screen picker or clicked Stop Sharing in OS bar),
        // cleanly unpublish LiveKit track and notify Soundhouse!
        if gen_atomic.load(Ordering::Relaxed) == gen {
            if let Ok(mut g) = cell.lock() {
                *g = None;
            }
            if is_screen {
                if let Ok(mut g) = screen_i420_cell().lock() {
                    *g = None;
                }
                if super::snapshot().go_live {
                    super::stop_go_live();
                } else {
                    super::stop_screen_share();
                }
            } else {
                super::stop_camera();
            }
            voice::render_lobby_video_frame();
            notify_ui_subscribers();
        }
    });
}

pub(super) fn start_os_screen_capture(source_types: u32) {
    spawn_capture_process(true, source_types, &SCREEN_CAPTURE_GEN, screen_frame_cell());
}

pub(super) fn stop_os_screen_capture() {
    SCREEN_CAPTURE_GEN.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut g) = screen_frame_cell().lock() {
        *g = None;
    }
    if let Ok(mut g) = screen_i420_cell().lock() {
        *g = None;
    }
}

pub(super) fn start_os_camera_capture() {
    spawn_capture_process(false, 0, &CAMERA_CAPTURE_GEN, camera_frame_cell());
}

pub(super) fn stop_os_camera_capture() {
    CAMERA_CAPTURE_GEN.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut g) = camera_frame_cell().lock() {
        *g = None;
    }
}

