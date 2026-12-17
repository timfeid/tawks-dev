//! Stream Studio (OBS-style scenes, sources, audio mix, and output presets).

use super::capture::{
    start_os_camera_capture, start_os_screen_capture, stop_os_camera_capture,
    stop_os_screen_capture,
};
use super::{mutate_state, notify_ui_subscribers, snapshot, StudioSceneItem, StudioSourceItem};
use crate::voice;

pub(super) fn default_studio_scenes() -> Vec<StudioSceneItem> {
    vec![
        StudioSceneItem {
            id: "scene-screen".into(),
            name: "Screen".into(),
            hotkey: "Ctrl Alt 1".into(),
            sources: vec![
                StudioSourceItem {
                    id: "src-cam-pip".into(),
                    kind: "camera".into(),
                    name: "Camera".into(),
                    visible: true,
                    locked: false,
                    include_audio: false,
                },
                StudioSourceItem {
                    id: "src-display".into(),
                    kind: "display".into(),
                    name: "Whole screen".into(),
                    visible: true,
                    locked: false,
                    include_audio: true,
                },
                StudioSourceItem {
                    id: "src-bg".into(),
                    kind: "color".into(),
                    name: "Background".into(),
                    visible: true,
                    locked: true,
                    include_audio: false,
                },
            ],
        },
        StudioSceneItem {
            id: "scene-camera".into(),
            name: "Camera".into(),
            hotkey: "Ctrl Alt 2".into(),
            sources: vec![
                StudioSourceItem {
                    id: "src-nameplate".into(),
                    kind: "nameplate".into(),
                    name: "Name plate".into(),
                    visible: true,
                    locked: false,
                    include_audio: false,
                },
                StudioSourceItem {
                    id: "src-cam-full".into(),
                    kind: "camera".into(),
                    name: "Camera".into(),
                    visible: true,
                    locked: false,
                    include_audio: false,
                },
            ],
        },
        StudioSceneItem {
            id: "scene-brb".into(),
            name: "Back soon".into(),
            hotkey: "Ctrl Alt 3".into(),
            sources: vec![
                StudioSourceItem {
                    id: "src-msg".into(),
                    kind: "text".into(),
                    name: "Message".into(),
                    visible: true,
                    locked: false,
                    include_audio: false,
                },
                StudioSourceItem {
                    id: "src-hold-bg".into(),
                    kind: "color".into(),
                    name: "Background".into(),
                    visible: true,
                    locked: true,
                    include_audio: false,
                },
            ],
        },
    ]
}


// ── Stream Studio Controls (`studio-dialog.svelte` 1:1) ──

pub fn studio_select_scene(idx: usize) {
    mutate_state(|s| {
        if idx < s.studio_scenes.len() {
            s.studio_active_scene_idx = idx;
            s.studio_selected_source_idx = 0;
            s.go_live_scene = s.studio_scenes[idx].name.clone();
        }
    });
    voice::render_lobby_video_frame();
    notify_ui_subscribers();
}

pub fn studio_add_scene() {
    mutate_state(|s| {
        if s.studio_scenes.len() < 12 {
            let n = s.studio_scenes.len() + 1;
            s.studio_scenes.push(StudioSceneItem {
                id: format!("scene-{n}"),
                name: format!("Scene {n}"),
                hotkey: String::new(),
                sources: vec![StudioSourceItem {
                    id: format!("src-bg-{n}"),
                    kind: "color".into(),
                    name: "Background".into(),
                    visible: true,
                    locked: true,
                    include_audio: false,
                }],
            });
            s.studio_active_scene_idx = s.studio_scenes.len() - 1;
            s.studio_selected_source_idx = 0;
            s.go_live_scene = s.studio_scenes[s.studio_active_scene_idx].name.clone();
        }
    });
    notify_ui_subscribers();
}

pub fn studio_duplicate_scene() {
    mutate_state(|s| {
        if s.studio_scenes.len() < 12 {
            if let Some(cur) = s.studio_scenes.get(s.studio_active_scene_idx).cloned() {
                let n = s.studio_scenes.len() + 1;
                let mut copy = cur;
                copy.id = format!("scene-copy-{n}");
                copy.name = format!("{} copy", copy.name);
                copy.hotkey.clear();
                s.studio_scenes.push(copy);
                s.studio_active_scene_idx = s.studio_scenes.len() - 1;
                s.go_live_scene = s.studio_scenes[s.studio_active_scene_idx].name.clone();
            }
        }
    });
    notify_ui_subscribers();
}

pub fn studio_delete_scene() {
    mutate_state(|s| {
        if s.studio_scenes.len() > 1 && s.studio_active_scene_idx < s.studio_scenes.len() {
            s.studio_scenes.remove(s.studio_active_scene_idx);
            s.studio_active_scene_idx = s
                .studio_active_scene_idx
                .min(s.studio_scenes.len().saturating_sub(1));
            s.studio_selected_source_idx = 0;
            s.go_live_scene = s.studio_scenes[s.studio_active_scene_idx].name.clone();
        }
    });
    notify_ui_subscribers();
}

pub fn studio_select_source(idx: usize) {
    mutate_state(|s| {
        if let Some(sc) = s.studio_scenes.get(s.studio_active_scene_idx) {
            if idx < sc.sources.len() {
                s.studio_selected_source_idx = idx;
            }
        }
    });
    notify_ui_subscribers();
}

pub fn studio_add_source(kind: &str, name: &str) {
    mutate_state(|s| {
        if let Some(sc) = s.studio_scenes.get_mut(s.studio_active_scene_idx) {
            if sc.sources.len() < 24 {
                let n = sc.sources.len() + 1;
                sc.sources.insert(
                    0,
                    StudioSourceItem {
                        id: format!("src-{kind}-{n}"),
                        kind: kind.to_string(),
                        name: name.to_string(),
                        visible: true,
                        locked: false,
                        include_audio: kind == "display",
                    },
                );
                s.studio_selected_source_idx = 0;
            }
        }
    });
    notify_ui_subscribers();
}

pub fn studio_toggle_source_visible(idx: usize) {
    mutate_state(|s| {
        if let Some(sc) = s.studio_scenes.get_mut(s.studio_active_scene_idx) {
            if let Some(src) = sc.sources.get_mut(idx) {
                src.visible = !src.visible;
            }
        }
    });
    voice::render_lobby_video_frame();
    notify_ui_subscribers();
}

pub fn studio_toggle_source_locked(idx: usize) {
    mutate_state(|s| {
        if let Some(sc) = s.studio_scenes.get_mut(s.studio_active_scene_idx) {
            if let Some(src) = sc.sources.get_mut(idx) {
                src.locked = !src.locked;
            }
        }
    });
    notify_ui_subscribers();
}

pub fn studio_remove_selected_source() {
    mutate_state(|s| {
        let sel = s.studio_selected_source_idx;
        if let Some(sc) = s.studio_scenes.get_mut(s.studio_active_scene_idx) {
            if sel < sc.sources.len() {
                sc.sources.remove(sel);
                s.studio_selected_source_idx = sel.min(sc.sources.len().saturating_sub(1));
            }
        }
    });
    voice::render_lobby_video_frame();
    notify_ui_subscribers();
}

pub fn studio_toggle_capture(kind: &str) {
    if kind == "camera" {
        let was = snapshot().studio_capturing_camera;
        if was {
            stop_os_camera_capture();
            mutate_state(|s| s.studio_capturing_camera = false);
        } else {
            start_os_camera_capture();
            mutate_state(|s| s.studio_capturing_camera = true);
        }
    } else {
        let was = snapshot().studio_capturing_screen;
        if was {
            stop_os_screen_capture();
            mutate_state(|s| s.studio_capturing_screen = false);
        } else {
            let types = if kind == "window" { 2 } else { 1 };
            start_os_screen_capture(types);
            mutate_state(|s| s.studio_capturing_screen = true);
        }
    }
    voice::render_lobby_video_frame();
    notify_ui_subscribers();
}

pub fn studio_cycle_res() {
    mutate_state(|s| {
        s.studio_res = if s.studio_res == "1080p" {
            "720p".into()
        } else {
            "1080p".into()
        };
    });
    notify_ui_subscribers();
}

pub fn studio_cycle_fps() {
    mutate_state(|s| {
        s.studio_fps = if s.studio_fps == 30 { 60 } else { 30 };
    });
    notify_ui_subscribers();
}

pub fn studio_cycle_quality() {
    mutate_state(|s| {
        s.studio_quality = match s.studio_quality.as_str() {
            "low" => "balanced".into(),
            "balanced" => "high".into(),
            _ => "low".into(),
        };
    });
    notify_ui_subscribers();
}

pub fn studio_toggle_transition() {
    mutate_state(|s| {
        s.studio_transition = if s.studio_transition == "fade" {
            "cut".into()
        } else {
            "fade".into()
        };
    });
    notify_ui_subscribers();
}

pub fn studio_toggle_mic_in_stream() {
    mutate_state(|s| s.studio_mic_in_stream = !s.studio_mic_in_stream);
    notify_ui_subscribers();
}

pub fn studio_toggle_mic_mute() {
    mutate_state(|s| s.studio_mic_muted = !s.studio_mic_muted);
    notify_ui_subscribers();
}

pub fn studio_bitrate_label(res: &str, fps: u32, quality: &str) -> String {
    let base: f32 = match (res, fps) {
        ("720p", 60) => 4.0,
        ("720p", _) => 2.5,
        (_, 60) => 8.0,
        _ => 4.5,
    };
    let mult: f32 = match quality {
        "low" => 0.6,
        "high" => 1.4,
        _ => 1.0,
    };
    format!("Up to {:.1} Mbps.", base * mult)
}

