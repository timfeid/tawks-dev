//! LiveKit native WebRTC room worker: microphone/screen/camera publishing,
//! high-simulcast 1080p remote video decoding, and per-user/TV volume-controlled remote audio mixing.

use super::video::{i420_to_rgba_native, packed_i420_to_buffer, render_outgoing_video_frame, rgba_to_i420};
use super::{
    clear_remote_video_tracks, get_user_volume, mutate_state, notify_ui_subscribers,
    register_remote_video_track, rt, screen_i420_cell, snapshot, unregister_remote_video_track,
    RtcCmd, AUDIO_RECV, FRAMES_RECV, FRAMES_SENT, MIC_AUDIO_TX, RECV_VIDEO_FPS, RECV_VIDEO_H,
    RECV_VIDEO_W, RTC_TX, STAGE_H, STAGE_W,
};
use crate::sounds::{self, RemoteTrackKind, SoundName};
use crate::voice;
use futures_util::{FutureExt, StreamExt};
use livekit::options::{AudioEncoding, TrackPublishOptions, VideoCodec, VideoEncoding};
use livekit::prelude::*;
use livekit::track::VideoQuality;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use livekit::webrtc::prelude::{
    AudioSourceOptions, RtcAudioSource, RtcVideoSource, VideoBuffer, VideoFrame, VideoResolution,
    VideoRotation,
};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_stream::native::NativeVideoStream;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{self, UnboundedSender};

/// Feed processed mono `f32` mic samples from `voice.rs` into the active LiveKit `NativeAudioSource`.
pub fn feed_mic_pcm_f32(samples: &[f32], sample_rate: u32) {
    let Some(tx) = MIC_AUDIO_TX
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
    else {
        return;
    };
    if samples.is_empty() {
        return;
    }
    // Resample simply to 48 kHz mono i16 if device rate differs
    let out: Vec<i16> = if sample_rate == 48_000 || sample_rate == 0 {
        samples
            .iter()
            .map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
            .collect()
    } else {
        let ratio = 48_000.0 / sample_rate as f32;
        let target_len = ((samples.len() as f32) * ratio).round().max(1.0) as usize;
        (0..target_len)
            .map(|i| {
                let src_i = ((i as f32) / ratio).min((samples.len() - 1) as f32) as usize;
                (samples[src_i].clamp(-1.0, 1.0) * 32767.0) as i16
            })
            .collect()
    };
    let _ = tx.send(out);
}

fn is_unannounced_identity(ident: &str) -> bool {
    ident == "tawks-tv" || ident.starts_with("tawks-") || ident.starts_with("bot-")
}

fn spawn_remote_audio_reader(
    track_key: String,
    ident: String,
    is_screen_audio: bool,
    at: RemoteAudioTrack,
) {
    let is_tv_av = ident == "tawks-tv" || is_screen_audio;
    let is_media = is_tv_av || ident == "tawks-music";
    let want_ch: i32 = if is_media { 2 } else { 1 };
    let track_kind = if is_tv_av {
        RemoteTrackKind::TvMedia
    } else if is_media {
        RemoteTrackKind::Media
    } else {
        RemoteTrackKind::Voice
    };
    eprintln!(
        "[livekit] subscribed to remote audio track '{track_key}' from '{ident}' (media={is_media}, ch={want_ch})"
    );
    let mut astream = NativeAudioStream::new(at.rtc_track(), sounds::MIX_RATE as i32, want_ch);
    tokio::spawn(async move {
        while let Some(frame) = astream.next().await {
            AUDIO_RECV.fetch_add(1, Ordering::Relaxed);
            let gain = if ident == "tawks-tv" {
                (get_user_volume("tv") as f32) / 100.0
            } else if is_screen_audio {
                let key = format!("{ident}:screen");
                let spec = get_user_volume(&key);
                let st = get_user_volume("stage");
                // Use explicit per-stream slider if moved, else shared stage volume
                let eff = if spec != 100 { spec } else { st };
                (eff as f32) / 100.0
            } else {
                (get_user_volume(&ident) as f32) / 100.0
            };
            if gain <= 0.001 {
                continue;
            }
            let ch = (frame.num_channels as usize).max(1);
            let sr = frame.sample_rate;
            if ch >= 2 && is_media {
                // Preserve full 48 kHz stereo imaging for Lobby TV & screen shares
                let n_frames = frame.data.len() / ch;
                if sr > 0 && sr != sounds::MIX_RATE {
                    let mut left = Vec::with_capacity(n_frames);
                    let mut right = Vec::with_capacity(n_frames);
                    for chunk in frame.data.chunks_exact(ch) {
                        left.push((chunk[0] as f32 / 32768.0) * gain);
                        right.push((chunk[1] as f32 / 32768.0) * gain);
                    }
                    let l48 = sounds::resample_mono_f32(&left, sr, sounds::MIX_RATE);
                    let r48 = sounds::resample_mono_f32(&right, sr, sounds::MIX_RATE);
                    let stereo: Vec<(f32, f32)> = l48.into_iter().zip(r48).collect();
                    sounds::push_remote_audio_stereo(&track_key, track_kind, &stereo);
                } else {
                    let mut stereo = Vec::with_capacity(n_frames);
                    for chunk in frame.data.chunks_exact(ch) {
                        stereo.push((
                            (chunk[0] as f32 / 32768.0) * gain,
                            (chunk[1] as f32 / 32768.0) * gain,
                        ));
                    }
                    sounds::push_remote_audio_stereo(&track_key, track_kind, &stereo);
                }
            } else {
                let mut mono = Vec::with_capacity(frame.data.len() / ch + 1);
                if ch == 1 {
                    for &s in frame.data.iter() {
                        mono.push((s as f32 / 32768.0) * gain);
                    }
                } else {
                    for chunk in frame.data.chunks(ch) {
                        let sum: f32 = chunk.iter().map(|&s| s as f32 / 32768.0).sum();
                        mono.push((sum / chunk.len() as f32) * gain);
                    }
                }
                let final_mono = if sr > 0 && sr != sounds::MIX_RATE {
                    sounds::resample_mono_f32(&mono, sr, sounds::MIX_RATE)
                } else {
                    mono
                };
                let stereo: Vec<(f32, f32)> = final_mono.into_iter().map(|s| (s, s)).collect();
                sounds::push_remote_audio_stereo(&track_key, track_kind, &stereo);
            }
        }
        sounds::remove_remote_audio(&track_key);
    });
}

fn spawn_remote_video_reader(
    track_key: String,
    ident: String,
    publication: RemoteTrackPublication,
    vt: RemoteVideoTrack,
    active_video_sids: &Arc<Mutex<HashSet<String>>>,
    update_stage_meta: bool,
) {
    let inserted = active_video_sids
        .lock()
        .map(|mut s| s.insert(track_key.clone()))
        .unwrap_or(false);
    if !inserted {
        return;
    }
    let simulcasted = publication.simulcasted();
    let mime = publication.mime_type();
    let dim = publication.dimension();
    eprintln!(
        "[livekit] subscribed to remote video track '{track_key}' from '{ident}' (source={:?}, mime='{mime}', dim={}x{}, simulcast={simulcasted}, muted={})",
        publication.source(),
        dim.0,
        dim.1,
        publication.is_muted(),
    );
    // Only send quality/dimension overrides for simulcasted tracks; non-simulcast tracks
    // (like tawks-tv) already deliver their native stream directly without UpdateTrackSettings.
    if simulcasted {
        publication.set_video_quality(VideoQuality::High);
        publication.update_video_dimensions(TrackDimension(1920, 1080));
    }
    if update_stage_meta {
        let src_label = if ident == "tawks-tv" {
            "Live TV Stream".to_string()
        } else if publication.source() == TrackSource::Screenshare {
            format!("Screen Share · {ident}")
        } else {
            format!("Camera · {ident}")
        };
        if !is_unannounced_identity(&ident) {
            sounds::play_stream_sound(true);
        }
        mutate_state(|s| {
            s.stage_source = src_label;
            s.stage_audio_key = if ident == "tawks-tv" {
                "tv".into()
            } else {
                "stage".into()
            };
        });
    }
    register_remote_video_track(track_key.clone(), ident.clone());
    let sids_cleanup = active_video_sids.clone();
    let mut vstream = NativeVideoStream::new(vt.rtc_track());
    tokio::spawn(async move {
        let mut fps_win = Instant::now();
        let mut fps_cnt: u32 = 0;
        let mut perf_win = Instant::now();
        let mut perf_frames: u32 = 0;
        let mut perf_dropped: u32 = 0;
        let mut perf_i420_us: u64 = 0;
        let mut perf_copy_us: u64 = 0;
        let mut logged_first = false;
        let mut logged_raw = false;
        while let Some(mut frame) = vstream.next().await {
            // Drop stale queued frames under load so video stays low-latency
            while let Some(Some(newer)) = vstream.next().now_or_never() {
                frame = newer;
                perf_dropped = perf_dropped.saturating_add(1);
            }
            if !logged_raw {
                logged_raw = true;
                eprintln!(
                    "[livekit] raw video frame from '{ident}' ({track_key}): buf_type={:?}, dim={}x{}",
                    frame.buffer.buffer_type(),
                    frame.buffer.width(),
                    frame.buffer.height(),
                );
            }
            let prev = FRAMES_RECV.fetch_add(1, Ordering::Relaxed);
            // Skip CPU plane copy & renderer wakeups while the user is on Chat/Settings or paused in PiP
            if super::is_pip_locally_paused()
                || (prev > 0 && !forma_core::is_canvas_recently_visible("lobby-video-surface"))
            {
                continue;
            }
            let t0 = Instant::now();
            let i420 = frame.buffer.to_i420();
            let t1 = Instant::now();
            let out_w = i420.width();
            let out_h = i420.height();
            if out_w < 2 || out_h < 2 {
                continue;
            }
            RECV_VIDEO_W.store(out_w, Ordering::Relaxed);
            RECV_VIDEO_H.store(out_h, Ordering::Relaxed);
            if !logged_first {
                logged_first = true;
                eprintln!(
                    "[livekit] first video frame from '{ident}' ({track_key}): gpu-yuv={}x{}",
                    out_w,
                    out_h,
                );
            }
            fps_cnt = fps_cnt.saturating_add(1);
            let el = fps_win.elapsed();
            if el >= Duration::from_secs(1) {
                let fps = ((fps_cnt as f64) / el.as_secs_f64()).round() as u32;
                RECV_VIDEO_FPS.store(fps, Ordering::Relaxed);
                fps_cnt = 0;
                fps_win = Instant::now();
            }
            // Copy planar I420 (3.1 MB at 1080p vs 8.3 MB RGBA) directly into pooled buffers for
            // dedicated GPU R8Unorm Y/U/V texture upload — zero CPU YUV->RGBA conversion!
            let (sy, su, sv) = i420.strides();
            let (yp, up, vp) = i420.data();
            let cw = out_w.div_ceil(2);
            let ch = out_h.div_ceil(2);
            let y_need = (sy as usize).saturating_mul(out_h as usize).min(yp.len());
            let u_need = (su as usize).saturating_mul(ch as usize).min(up.len());
            let v_need = (sv as usize).saturating_mul(ch as usize).min(vp.len());
            if y_need >= (out_w * out_h) as usize
                && u_need >= (cw * ch) as usize
                && v_need >= (cw * ch) as usize
            {
                // On Windows DX12 (`D3D12_TEXTURE_DATA_PITCH_ALIGNMENT = 256`), pad unaligned row
                // strides on this background decode thread so `wgpu` DX12 `queue.write_texture` on
                // the UI thread hits the fast single-memcpy path instead of 1,080+ per-row copies.
                let copy_plane = |src: &[u8], w: u32, h: u32, src_stride: u32| -> (u32, Vec<u8>) {
                    let row_w = w as usize;
                    let s_stride = src_stride as usize;
                    let dst_stride = if cfg!(target_os = "windows") && src_stride % 256 != 0 {
                        (w.div_ceil(256) * 256) as usize
                    } else {
                        s_stride
                    };
                    let need = dst_stride * (h as usize);
                    let mut buf = forma_core::take_canvas_buffer(need);
                    if dst_stride == s_stride && src.len() >= need {
                        buf.copy_from_slice(&src[..need]);
                    } else {
                        for row in 0..(h as usize) {
                            let s0 = row * s_stride;
                            let d0 = row * dst_stride;
                            let n = row_w.min(src.len().saturating_sub(s0));
                            buf[d0..d0 + n].copy_from_slice(&src[s0..s0 + n]);
                        }
                    }
                    (dst_stride as u32, buf)
                };
                let (dy, y_buf) = copy_plane(yp, out_w, out_h, sy);
                let (du, u_buf) = copy_plane(up, cw, ch, su);
                let (dv, v_buf) = copy_plane(vp, cw, ch, sv);
                forma_core::update_canvas_yuv(
                    "lobby-video-surface",
                    out_w,
                    out_h,
                    dy,
                    du,
                    dv,
                    y_buf,
                    u_buf,
                    v_buf,
                );
            } else {
                let (rw, rh, rgba) = i420_to_rgba_native(&i420);
                forma_core::update_canvas_rgba("lobby-video-surface", rw, rh, rgba);
            }
            let t2 = Instant::now();
            perf_frames += 1;
            perf_i420_us += (t1 - t0).as_micros() as u64;
            perf_copy_us += (t2 - t1).as_micros() as u64;
            let pel = perf_win.elapsed();
            if pel >= Duration::from_secs(5) {
                let secs = pel.as_secs_f64();
                let rfps = (perf_frames as f64) / secs;
                let n = perf_frames.max(1) as f64;
                eprintln!(
                    "[livekit-video] recv_fps={rfps:.1} dropped={perf_dropped} to_i420={:.2}ms copy={:.2}ms dim={}x{}",
                    (perf_i420_us as f64) / n / 1000.0,
                    (perf_copy_us as f64) / n / 1000.0,
                    out_w,
                    out_h
                );
                perf_win = Instant::now();
                perf_frames = 0;
                perf_dropped = 0;
                perf_i420_us = 0;
                perf_copy_us = 0;
            }
            if prev == 0 {
                notify_ui_subscribers();
            }
        }
        eprintln!("[livekit] video stream ended for '{ident}' ({track_key})");
        if let Ok(mut s) = sids_cleanup.lock() {
            s.remove(&track_key);
        }
        unregister_remote_video_track(&track_key);
    });
}

#[cfg(target_os = "macos")]
extern "C" {
    fn forma_install_macos_h264_decoder_fix();
}

fn ensure_webrtc_runtime_fixes() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        #[cfg(target_os = "macos")]
        unsafe {
            forma_install_macos_h264_decoder_fix();
        }
        let sink = webrtc_sys::webrtc::ffi::new_log_sink(|msg, sev| {
            use webrtc_sys::webrtc::ffi::LoggingSeverity;
            if matches!(sev, LoggingSeverity::Error) {
                let trimmed = msg.trim();
                if !trimmed.is_empty() {
                    eprintln!("[webrtc/Error] {trimmed}");
                }
            }
        });
        std::mem::forget(sink);
    });
}

fn ensure_rtc_worker() -> UnboundedSender<RtcCmd> {
    ensure_webrtc_runtime_fixes();
    let cell = RTC_TX.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tx) = guard.as_ref() {
        return tx.clone();
    }
    let (tx, mut rx) = mpsc::unbounded_channel::<RtcCmd>();
    *guard = Some(tx.clone());

    rt().spawn(async move {
        let mut active_room: Option<Arc<Room>> = None;
        let mut active_room_label = String::new();
        let mut watch_room: Option<Arc<Room>> = None;
        let mut watch_event_task: Option<tokio::task::JoinHandle<()>> = None;
        let mut local_mic_track: Option<LocalAudioTrack> = None;
        let mut audio_task: Option<tokio::task::JoinHandle<()>> = None;
        let mut event_task: Option<tokio::task::JoinHandle<()>> = None;
        let mut screen_pub: Option<(TrackSid, tokio::task::JoinHandle<()>)> = None;
        let mut cam_pub: Option<(TrackSid, tokio::task::JoinHandle<()>)> = None;

        while let Some(cmd) = rx.recv().await {
            match cmd {
                RtcCmd::SetMicMuted(muted) => {
                    if let Some(ref tr) = local_mic_track {
                        if muted {
                            tr.mute();
                        } else {
                            tr.unmute();
                        }
                    }
                }
                RtcCmd::DisconnectWatch => {
                    if let Some(h) = watch_event_task.take() {
                        h.abort();
                    }
                    if let Some(r) = watch_room.take() {
                        let _ = r.close().await;
                    }
                    if active_room.is_none() {
                        sounds::clear_all_remote_audio();
                        clear_remote_video_tracks(None);
                        mutate_state(|s| {
                            s.livekit_connected = false;
                            s.livekit_room.clear();
                        });
                    } else {
                        clear_remote_video_tracks(Some("tawks-tv"));
                    }
                }
                RtcCmd::ConnectWatch {
                    url,
                    token,
                    room_label,
                } => {
                    if let Some(h) = watch_event_task.take() {
                        h.abort();
                    }
                    if let Some(r) = watch_room.take() {
                        let _ = r.close().await;
                    }
                    let mut opts = RoomOptions::default();
                    opts.auto_subscribe = true;
                    if let Ok((room, mut events)) = Room::connect(&url, &token, opts).await {
                        let room = Arc::new(room);
                        watch_room = Some(room.clone());
                        if active_room.is_none() {
                            let lbl = room_label.clone();
                            mutate_state(|s| {
                                s.livekit_connected = true;
                                s.livekit_room = lbl;
                            });
                        }
                        sounds::ensure_audio_mixer();
                        let watch_audio_sids: Arc<Mutex<HashSet<String>>> =
                            Arc::new(Mutex::new(HashSet::new()));
                        let watch_video_sids: Arc<Mutex<HashSet<String>>> =
                            Arc::new(Mutex::new(HashSet::new()));
                        for (_, participant) in room.remote_participants() {
                            let ident = participant.identity().to_string();
                            for (sid, pub_track) in participant.track_publications() {
                                let key = format!("watch:{sid}");
                                match pub_track.track() {
                                    Some(RemoteTrack::Audio(at)) => {
                                        let is_scr =
                                            pub_track.source() == TrackSource::ScreenshareAudio;
                                        if watch_audio_sids
                                            .lock()
                                            .map(|mut s| s.insert(key.clone()))
                                            .unwrap_or(false)
                                        {
                                            spawn_remote_audio_reader(key, ident.clone(), is_scr, at);
                                        }
                                    }
                                    Some(RemoteTrack::Video(vt)) => {
                                        spawn_remote_video_reader(
                                            key,
                                            ident.clone(),
                                            pub_track,
                                            vt,
                                            &watch_video_sids,
                                            false,
                                        );
                                    }
                                    None => {
                                        if !pub_track.is_subscribed() {
                                            pub_track.set_subscribed(true);
                                        }
                                    }
                                }
                            }
                        }
                        let sids_w = watch_audio_sids.clone();
                        let vsids_w = watch_video_sids.clone();
                        watch_event_task = Some(tokio::spawn(async move {
                            while let Some(ev) = events.recv().await {
                                match ev {
                                    RoomEvent::TrackPublished {
                                        publication,
                                        participant,
                                    } => {
                                        eprintln!(
                                            "[livekit/watch] TrackPublished '{}' from '{}' ({:?}, sub={})",
                                            publication.sid(),
                                            participant.identity(),
                                            publication.kind(),
                                            publication.is_subscribed(),
                                        );
                                        if !publication.is_subscribed() {
                                            publication.set_subscribed(true);
                                        }
                                    }
                                    RoomEvent::TrackSubscriptionFailed {
                                        track_sid,
                                        error,
                                        participant,
                                    } => {
                                        eprintln!(
                                            "[livekit/watch] TrackSubscriptionFailed '{track_sid}' from '{}': {error}",
                                            participant.identity(),
                                        );
                                    }
                                    RoomEvent::TrackSubscribed {
                                        track,
                                        publication,
                                        participant,
                                    } => {
                                        let ident = participant.identity().to_string();
                                        let key = format!("watch:{}", publication.sid());
                                        match track {
                                            RemoteTrack::Video(vt) => {
                                                spawn_remote_video_reader(
                                                    key,
                                                    ident,
                                                    publication,
                                                    vt,
                                                    &vsids_w,
                                                    false,
                                                );
                                            }
                                            RemoteTrack::Audio(at) => {
                                                let is_scr = publication.source()
                                                    == TrackSource::ScreenshareAudio;
                                                if sids_w
                                                    .lock()
                                                    .map(|mut s| s.insert(key.clone()))
                                                    .unwrap_or(false)
                                                {
                                                    spawn_remote_audio_reader(key, ident, is_scr, at);
                                                }
                                            }
                                        }
                                    }
                                    RoomEvent::TrackUnsubscribed {
                                        track, publication, ..
                                    } => {
                                        let key = format!("watch:{}", publication.sid());
                                        match track {
                                            RemoteTrack::Audio(_) => {
                                                if let Ok(mut s) = sids_w.lock() {
                                                    s.remove(&key);
                                                }
                                                sounds::remove_remote_audio(&key);
                                            }
                                            RemoteTrack::Video(_) => {
                                                if let Ok(mut s) = vsids_w.lock() {
                                                    s.remove(&key);
                                                }
                                                unregister_remote_video_track(&key);
                                            }
                                        }
                                    }
                                    RoomEvent::Disconnected { .. } => {
                                        clear_remote_video_tracks(Some("tawks-tv"));
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }));
                        eprintln!("[livekit] connected watch room '{room_label}'");
                    }
                }
                RtcCmd::Disconnect => {
                    voice::set_remote_listeners_present(false);
                    local_mic_track = None;
                    active_room_label.clear();
                    sounds::clear_all_remote_audio();
                    clear_remote_video_tracks(None);
                    if let Some((sid, h)) = screen_pub.take() {
                        h.abort();
                        if let Some(ref r) = active_room {
                            let _ = r.local_participant().unpublish_track(&sid).await;
                        }
                    }
                    if let Some((sid, h)) = cam_pub.take() {
                        h.abort();
                        if let Some(ref r) = active_room {
                            let _ = r.local_participant().unpublish_track(&sid).await;
                        }
                    }
                    if let Some(h) = audio_task.take() {
                        h.abort();
                    }
                    if let Some(h) = event_task.take() {
                        h.abort();
                    }
                    if let Ok(mut g) = MIC_AUDIO_TX.get_or_init(|| Mutex::new(None)).lock() {
                        *g = None;
                    }
                    if let Some(r) = active_room.take() {
                        let _ = r.close().await;
                    }
                    mutate_state(|s| {
                        s.livekit_connected = false;
                        s.livekit_room.clear();
                    });
                }
                RtcCmd::Connect {
                    url,
                    token,
                    room_label,
                    can_publish,
                } => {
                    // Web parity (`browser.svelte.ts:378-390`): skip tearing down if already in this room!
                    if active_room.is_some() && active_room_label == room_label {
                        continue;
                    }
                    // Clean up previous LiveKit room cleanly
                    voice::set_remote_listeners_present(false);
                    local_mic_track = None;
                    active_room_label.clear();
                    sounds::clear_all_remote_audio();
                    clear_remote_video_tracks(None);
                    if let Some((sid, h)) = screen_pub.take() {
                        h.abort();
                        if let Some(ref r) = active_room {
                            let _ = r.local_participant().unpublish_track(&sid).await;
                        }
                    }
                    if let Some((sid, h)) = cam_pub.take() {
                        h.abort();
                        if let Some(ref r) = active_room {
                            let _ = r.local_participant().unpublish_track(&sid).await;
                        }
                    }
                    if let Some(h) = audio_task.take() {
                        h.abort();
                    }
                    if let Some(h) = event_task.take() {
                        h.abort();
                    }
                    if let Some(r) = active_room.take() {
                        let _ = r.close().await;
                    }

                    let mut opts = RoomOptions::default();
                    opts.auto_subscribe = true;
                    match Room::connect(&url, &token, opts).await {
                        Ok((room, mut events)) => {
                            let room = Arc::new(room);
                            active_room = Some(room.clone());
                            active_room_label = room_label.clone();
                            sounds::ensure_audio_mixer();
                            eprintln!("[livekit] connected to room '{room_label}' ({url})");
                            mutate_state(|s| {
                                s.livekit_connected = true;
                                s.livekit_room = room_label.clone();
                                s.last_error.clear();
                            });

                            // Publish real microphone track when seated in a lobby (`can_publish`).
                            // Real AEC3, DPDFNet/RNNoise, VAD lookahead, and compressor/AGC run natively
                            // in `aec.rs` + `voice.rs` before frames reach LiveKit.
                            if can_publish {
                                let vs_pub = voice::load_settings();
                                let bitrate_bps = (vs_pub.voice_bitrate_kbps as u64).clamp(32, 192) * 1000;
                                let src = NativeAudioSource::new(
                                    AudioSourceOptions {
                                        echo_cancellation: false,
                                        noise_suppression: false,
                                        auto_gain_control: false,
                                    },
                                    48_000,
                                    1,
                                    50, // 50ms low-latency queue (down from 200ms)
                                );
                                let track = LocalAudioTrack::create_audio_track(
                                    "microphone",
                                    RtcAudioSource::Native(src.clone()),
                                );
                                let cur_snap = snapshot();
                                if cur_snap.muted || cur_snap.deafened || voice::is_voice_settings_hold() {
                                    track.mute();
                                }
                                match room
                                    .local_participant()
                                    .publish_track(
                                        LocalTrack::Audio(track.clone()),
                                        TrackPublishOptions {
                                            source: TrackSource::Microphone,
                                            audio_encoding: Some(AudioEncoding {
                                                max_bitrate: bitrate_bps,
                                            }),
                                            dtx: true,
                                            red: true,
                                            ..Default::default()
                                        },
                                    )
                                    .await
                                {
                                    Ok(_) => {
                                        eprintln!(
                                            "[livekit] published local microphone track (Opus {} kbps, RED=on, DTX=on, 50ms queue)",
                                            bitrate_bps / 1000
                                        );
                                        local_mic_track = Some(track);
                                    }
                                    Err(e) => {
                                        eprintln!("[livekit] failed to publish microphone track: {e}");
                                    }
                                }

                                let (atx, mut arx) = mpsc::unbounded_channel::<Vec<i16>>();
                                if let Ok(mut g) = MIC_AUDIO_TX.get_or_init(|| Mutex::new(None)).lock() {
                                    *g = Some(atx);
                                }
                                audio_task = Some(tokio::spawn(async move {
                                    let mut pending: Vec<i16> = Vec::with_capacity(2048);
                                    while let Some(chunk) = arx.recv().await {
                                        if pending.is_empty() && chunk.len() == 960 {
                                            let frame = AudioFrame {
                                                data: chunk.into(),
                                                sample_rate: 48_000,
                                                num_channels: 1,
                                                samples_per_channel: 960,
                                            };
                                            let _ = src.capture_frame(&frame).await;
                                            continue;
                                        }
                                        pending.extend_from_slice(&chunk);
                                        while pending.len() >= 960 {
                                            let frame_data: Vec<i16> = pending.drain(..960).collect();
                                            let frame = AudioFrame {
                                                data: frame_data.into(),
                                                sample_rate: 48_000,
                                                num_channels: 1,
                                                samples_per_channel: 960,
                                            };
                                            let _ = src.capture_frame(&frame).await;
                                        }
                                    }
                                }));
                            }

                            // Deduplicate subscribed audio & video track readers already present at Room::connect time.
                            let active_audio_sids: Arc<Mutex<HashSet<String>>> =
                                Arc::new(Mutex::new(HashSet::new()));
                            let active_video_sids: Arc<Mutex<HashSet<String>>> =
                                Arc::new(Mutex::new(HashSet::new()));
                            let human_listeners = room
                                .remote_participants()
                                .values()
                                .filter(|p| !is_unannounced_identity(p.identity().as_str()))
                                .count();
                            voice::set_remote_listeners_present(human_listeners > 0);
                            for (_, participant) in room.remote_participants() {
                                let ident = participant.identity().to_string();
                                for (sid, pub_track) in participant.track_publications() {
                                    let key = sid.to_string();
                                    eprintln!(
                                        "[livekit] initial pub '{key}' from '{ident}' (kind={:?}, source={:?}, sub={}, has_track={})",
                                        pub_track.kind(),
                                        pub_track.source(),
                                        pub_track.is_subscribed(),
                                        pub_track.track().is_some(),
                                    );
                                    match pub_track.track() {
                                        Some(RemoteTrack::Audio(at)) => {
                                            let is_scr =
                                                pub_track.source() == TrackSource::ScreenshareAudio;
                                            let inserted = active_audio_sids
                                                .lock()
                                                .map(|mut s| s.insert(key.clone()))
                                                .unwrap_or(false);
                                            if inserted {
                                                spawn_remote_audio_reader(
                                                    key,
                                                    ident.clone(),
                                                    is_scr,
                                                    at,
                                                );
                                            }
                                        }
                                        Some(RemoteTrack::Video(vt)) => {
                                            spawn_remote_video_reader(
                                                key,
                                                ident.clone(),
                                                pub_track,
                                                vt,
                                                &active_video_sids,
                                                true,
                                            );
                                        }
                                        None => {
                                            if !pub_track.is_subscribed() {
                                                pub_track.set_subscribed(true);
                                            }
                                        }
                                    }
                                }
                            }

                            // Subscribe to LiveKit RoomEvents: remote video -> GPU Canvas, remote audio -> unified mixer!
                            let sids_ev = active_audio_sids.clone();
                            let vsids_ev = active_video_sids.clone();
                            let room_ev = room.clone();
                            event_task = Some(tokio::spawn(async move {
                                while let Some(ev) = events.recv().await {
                                    match ev {
                                        RoomEvent::ParticipantConnected(participant) => {
                                            let ident = participant.identity().to_string();
                                            if !is_unannounced_identity(&ident) {
                                                voice::set_remote_listeners_present(true);
                                                sounds::play_join_sound();
                                            }
                                        }
                                        RoomEvent::ParticipantDisconnected(participant) => {
                                            let ident = participant.identity().to_string();
                                            if !is_unannounced_identity(&ident) {
                                                let any_left = room_ev
                                                    .remote_participants()
                                                    .values()
                                                    .any(|p| {
                                                        let id_ref = p.identity();
                                                        let pid = id_ref.as_str();
                                                        pid != ident.as_str()
                                                            && !is_unannounced_identity(pid)
                                                    });
                                                voice::set_remote_listeners_present(any_left);
                                                sounds::play_named_sound(SoundName::Leave);
                                            }
                                        }
                                        RoomEvent::ActiveSpeakersChanged { speakers } => {
                                            let talking: HashSet<String> = speakers
                                                .iter()
                                                .map(|p| p.identity().to_string())
                                                .collect();
                                            let mut changed = false;
                                            mutate_state(|s| {
                                                for p in &mut s.participants {
                                                    let next = if p.is_self {
                                                        !s.muted
                                                            && !s.deafened
                                                            && (talking.contains(&p.id)
                                                                || voice::current_gate_status().open)
                                                    } else {
                                                        talking.contains(&p.id)
                                                            || talking.contains(&p.name)
                                                    };
                                                    if p.speaking != next {
                                                        p.speaking = next;
                                                        changed = true;
                                                    }
                                                }
                                            });
                                            if changed {
                                                notify_ui_subscribers();
                                            }
                                        }
                                        RoomEvent::TrackPublished {
                                            publication,
                                            participant,
                                        } => {
                                            eprintln!(
                                                "[livekit] TrackPublished '{}' from '{}' (kind={:?}, source={:?}, sub={})",
                                                publication.sid(),
                                                participant.identity(),
                                                publication.kind(),
                                                publication.source(),
                                                publication.is_subscribed(),
                                            );
                                            if !publication.is_subscribed() {
                                                publication.set_subscribed(true);
                                            }
                                        }
                                        RoomEvent::TrackSubscriptionFailed {
                                            track_sid,
                                            error,
                                            participant,
                                        } => {
                                            eprintln!(
                                                "[livekit] TrackSubscriptionFailed '{track_sid}' from '{}': {error}",
                                                participant.identity(),
                                            );
                                        }
                                        RoomEvent::TrackSubscribed {
                                            track,
                                            publication,
                                            participant,
                                        } => {
                                            let ident = participant.identity().to_string();
                                            let sid_key = publication.sid().to_string();
                                            match track {
                                                RemoteTrack::Video(vt) => {
                                                    spawn_remote_video_reader(
                                                        sid_key,
                                                        ident,
                                                        publication,
                                                        vt,
                                                        &vsids_ev,
                                                        true,
                                                    );
                                                }
                                                RemoteTrack::Audio(at) => {
                                                    let is_scr = publication.source()
                                                        == TrackSource::ScreenshareAudio;
                                                    let inserted = sids_ev
                                                        .lock()
                                                        .map(|mut s| s.insert(sid_key.clone()))
                                                        .unwrap_or(false);
                                                    if inserted {
                                                        spawn_remote_audio_reader(
                                                            sid_key, ident, is_scr, at,
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                        RoomEvent::TrackUnsubscribed {
                                            track,
                                            publication,
                                            participant,
                                        } => {
                                            let ident = participant.identity().to_string();
                                            let sid_key = publication.sid().to_string();
                                            match track {
                                                RemoteTrack::Audio(_) => {
                                                    if let Ok(mut s) = sids_ev.lock() {
                                                        s.remove(&sid_key);
                                                    }
                                                    sounds::remove_remote_audio(&sid_key);
                                                }
                                                RemoteTrack::Video(_) => {
                                                    if let Ok(mut s) = vsids_ev.lock() {
                                                        s.remove(&sid_key);
                                                    }
                                                    if !is_unannounced_identity(&ident) {
                                                        sounds::play_stream_sound(false);
                                                    }
                                                    unregister_remote_video_track(&sid_key);
                                                }
                                            }
                                        }
                                        RoomEvent::Reconnecting => {
                                            sounds::play_named_sound(SoundName::Disconnected);
                                        }
                                        RoomEvent::Disconnected { .. } => {
                                            voice::set_remote_listeners_present(false);
                                            sounds::clear_all_remote_audio();
                                            clear_remote_video_tracks(None);
                                            mutate_state(|s| s.livekit_connected = false);
                                            break;
                                        }
                                        _ => {}
                                    }
                                }
                            }));
                        }
                        Err(e) => {
                            eprintln!("[livekit] connect failed: {e}");
                            mutate_state(|s| {
                                s.livekit_connected = false;
                                s.last_error = format!("LiveKit connect failed: {e}");
                            });
                        }
                    }
                }
                RtcCmd::PublishVideo {
                    is_screen,
                    is_studio,
                    title,
                    scene,
                    width,
                    height,
                    fps,
                } => {
                    let slot = if is_screen { &mut screen_pub } else { &mut cam_pub };
                    if let Some((sid, h)) = slot.take() {
                        h.abort();
                        if let Some(ref r) = active_room {
                            let _ = r.local_participant().unpublish_track(&sid).await;
                        }
                    }
                    let Some(ref room) = active_room else {
                        continue;
                    };
                    let src = NativeVideoSource::new(
                        VideoResolution { width, height },
                        is_screen,
                    );
                    let track_name = if is_studio {
                        format!("studio:{title}")
                    } else if is_screen {
                        "screen-share".into()
                    } else {
                        "camera".into()
                    };
                    let track = LocalVideoTrack::create_video_track(
                        &track_name,
                        RtcVideoSource::Native(src.clone()),
                    );
                    let track_source = if is_screen {
                        TrackSource::Screenshare
                    } else {
                        TrackSource::Camera
                    };
                    let base_bitrate = if is_screen {
                        match (width, fps) {
                            (w, f) if w >= 1920 && f >= 50 => 8_000_000,
                            (w, _) if w >= 1920 => 5_500_000,
                            (_, f) if f >= 50 => 4_000_000,
                            _ => 2_500_000,
                        }
                    } else {
                        2_000_000
                    };
                    let max_bitrate = if is_studio {
                        match snapshot().studio_quality.as_str() {
                            "light" => (base_bitrate as f64 * 0.65) as u64,
                            "sharp" => (base_bitrate as f64 * 1.35) as u64,
                            _ => base_bitrate,
                        }
                    } else {
                        base_bitrate
                    };
                    if let Ok(pub_track) = room
                        .local_participant()
                        .publish_track(
                            LocalTrack::Video(track),
                            TrackPublishOptions {
                                source: track_source,
                                video_codec: VideoCodec::VP8,
                                video_encoding: Some(VideoEncoding {
                                    max_bitrate,
                                    max_framerate: fps as f64,
                                }),
                                simulcast: false,
                                ..Default::default()
                            },
                        )
                        .await
                    {
                        eprintln!("[livekit] published video '{track_name}' ({width}x{height} @ {fps}fps, {} kbps)", max_bitrate / 1000);
                        let sid = pub_track.sid();
                        let interval_us = (1_000_000 / fps.clamp(5, 60)) as u64;
                        let handle = tokio::spawn(async move {
                            let started = Instant::now();
                            let mut tick = 0u32;
                            let mut iv = tokio::time::interval(Duration::from_micros(interval_us));
                            iv.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                            loop {
                                iv.tick().await;
                                tick = tick.wrapping_add(1);
                                let ts_us = started.elapsed().as_micros() as i64;

                                // Read active scene dynamically so live scene switching updates outgoing frames immediately!
                                let active_scene = if is_studio {
                                    let cur_sc = snapshot().go_live_scene;
                                    if cur_sc.is_empty() { scene.clone() } else { cur_sc }
                                } else {
                                    scene.clone()
                                };

                                // Fast-path zero-math 1080p/720p I420 publish directly from PipeWire GStreamer!
                                let fast_i420 = if is_screen && (!is_studio || !active_scene.to_ascii_lowercase().contains("back")) {
                                    screen_i420_cell()
                                        .lock()
                                        .ok()
                                        .and_then(|g| g.as_ref().and_then(|(sw, sh, data)| {
                                            if *sw == width && *sh == height {
                                                packed_i420_to_buffer(data, width, height)
                                            } else {
                                                None
                                            }
                                        }))
                                } else {
                                    None
                                };

                                let i420 = if let Some(buf) = fast_i420 {
                                    buf
                                } else {
                                    let rgba = render_outgoing_video_frame(
                                        width, height, tick, is_screen, is_studio, &active_scene,
                                    );
                                    if width == STAGE_W && height == STAGE_H {
                                        forma_core::update_canvas_rgba(
                                            "lobby-video-surface",
                                            STAGE_W,
                                            STAGE_H,
                                            rgba.clone(),
                                        );
                                    }
                                    rgba_to_i420(&rgba, width, height)
                                };

                                src.capture_frame(&VideoFrame {
                                    rotation: VideoRotation::VideoRotation0,
                                    timestamp_us: ts_us,
                                    buffer: i420,
                                });
                                FRAMES_SENT.fetch_add(1, Ordering::Relaxed);
                            }
                        });
                        *slot = Some((sid, handle));
                    }
                }
                RtcCmd::UnpublishVideo { is_screen } => {
                    let slot = if is_screen { &mut screen_pub } else { &mut cam_pub };
                    if let Some((sid, h)) = slot.take() {
                        h.abort();
                        if let Some(ref r) = active_room {
                            let _ = r.local_participant().unpublish_track(&sid).await;
                        }
                    }
                }
            }
        }
    });

    tx
}

pub(super) fn send_rtc(cmd: RtcCmd) {
    let tx = ensure_rtc_worker();
    let _ = tx.send(cmd);
}


/// Standalone LiveKit watcher helper used in E2E tests to verify another client receives real
/// video frames published into a LiveKit room!
#[cfg(test)]
#[allow(dead_code)]
pub fn e2e_watch_livekit_for_video_frame(url: &str, token: &str, timeout_secs: u64) -> Result<(u32, u32), String> {
    let url = url.to_string();
    let token = token.to_string();
    rt().block_on(async move {
        let mut opts = RoomOptions::default();
        opts.auto_subscribe = true;
        let (room, mut events) = Room::connect(&url, &token, opts)
            .await
            .map_err(|e| format!("watcher connect failed: {e}"))?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
        let result = loop {
            let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
            if rem.is_zero() {
                break Err("timed out waiting for LiveKit video frame".into());
            }
            match tokio::time::timeout(rem, events.recv()).await {
                Ok(Some(RoomEvent::TrackSubscribed {
                    track: RemoteTrack::Video(vt),
                    ..
                })) => {
                    let mut vstream = NativeVideoStream::new(vt.rtc_track());
                    match tokio::time::timeout(Duration::from_secs(5), vstream.next()).await {
                        Ok(Some(frame)) => {
                            let i420 = frame.buffer.to_i420();
                            break Ok((i420.width(), i420.height()));
                        }
                        _ => break Err("video track subscribed but yielded no frame".into()),
                    }
                }
                Ok(Some(_)) => continue,
                Ok(None) => break Err("room event stream closed".into()),
                Err(_) => break Err("timed out waiting for TrackSubscribed".into()),
            }
        };
        let _ = room.close().await;
        result
    })
}

