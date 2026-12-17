//! Sidebar rearrangement & persistence mirroring `apps/tawks/src/lib/sidebar-layout.svelte.ts`.
//!
//! Supports dragging or press-and-holding to reorder:
//! - Hubs (niches) in `ChannelSidebar`
//! - Channels within a hub in `HubSection`
//! - DM & group conversations in `DmRail`
//!
//! Changes save locally (`~/.config/tawks/forma_sidebar_layout.json`) and sync to the live
//! Tawks backend (`rspc/account_sidebar_layout` & `rspc/account_sidebar_layout_patch`).

use crate::{stack, ChannelGroup, HubDef, RailItem};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StoredLayout {
    #[serde(default)]
    pub open: HashMap<String, bool>,
    #[serde(default)]
    pub order: Vec<String>,
    #[serde(default)]
    pub dms: Vec<String>,
    /// Per hub slug: flat ordered channel names (also synced to backend UUID map when available).
    #[serde(default)]
    pub channels: HashMap<String, Vec<String>>,
}

static LAYOUT_CACHE: OnceLock<Mutex<Option<StoredLayout>>> = OnceLock::new();
static LAYOUT_LISTENER: OnceLock<Mutex<Option<std::sync::Arc<dyn Fn() + Send + Sync>>>> =
    OnceLock::new();
static HUB_UUID_BY_SLUG: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static DM_UUID_BY_LABEL: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static DRAG_GEN: AtomicU64 = AtomicU64::new(1);

pub fn set_layout_listener(cb: impl Fn() + Send + Sync + 'static) {
    let mut g = LAYOUT_LISTENER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *g = Some(std::sync::Arc::new(cb));
}

pub fn clear_layout_listener() {
    let mut g = LAYOUT_LISTENER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *g = None;
}

fn notify_layout_changed() {
    let cb = LAYOUT_LISTENER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if let Some(cb) = cb {
        forma_core::post_ui_task(move || cb());
    }
}

fn layout_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("tawks")
            .join("forma_sidebar_layout.json"),
    )
}

pub fn register_hub_uuid(slug: &str, uuid: &str) {
    if slug.is_empty() || uuid.is_empty() {
        return;
    }
    if let Ok(mut g) = HUB_UUID_BY_SLUG.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        g.insert(slug.to_string(), uuid.to_string());
    }
}

pub fn hub_uuid_for_slug(slug: &str) -> Option<String> {
    HUB_UUID_BY_SLUG
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|g| g.get(slug).cloned())
}

pub fn register_dm_uuid(label: &str, uuid: &str) {
    if label.is_empty() || uuid.is_empty() {
        return;
    }
    if let Ok(mut g) = DM_UUID_BY_LABEL.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        g.insert(label.to_string(), uuid.to_string());
    }
}

fn is_parity_mode() -> bool {
    std::env::var("FORMA_PARITY_PORT").is_ok()
}

fn load_local_file() -> StoredLayout {
    if cfg!(test) || is_parity_mode() {
        return StoredLayout::default();
    }
    let Some(p) = layout_path() else {
        return StoredLayout::default();
    };
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_local_file(layout: &StoredLayout) {
    if cfg!(test) || is_parity_mode() {
        return;
    }
    let Some(p) = layout_path() else {
        return;
    };
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json_s) = serde_json::to_string_pretty(layout) {
        let _ = std::fs::write(p, json_s);
    }
}

fn merge_server_value(stored: &mut StoredLayout, sv: &serde_json::Value) {
    if let Some(obj) = sv.get("open").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(b) = v.as_bool() {
                stored.open.insert(k.clone(), b);
            }
        }
    }
    if let Some(arr) = sv.get("order").and_then(|v| v.as_array()) {
        let ids: Vec<String> = arr
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        if !ids.is_empty() {
            stored.order = ids;
        }
    }
    if let Some(arr) = sv.get("dms").and_then(|v| v.as_array()) {
        let mut combined: Vec<String> = sv
            .get("pinned")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        for v in arr.iter().filter_map(|v| v.as_str()) {
            if !combined.iter().any(|x| x == v) {
                combined.push(v.to_string());
            }
        }
        if !combined.is_empty() {
            stored.dms = combined;
        }
    }
}

fn current_layout() -> StoredLayout {
    let cell = LAYOUT_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(cached) = guard.as_ref() {
        return cached.clone();
    }
    let mut stored = load_local_file();
    // Merge saved server layout on top if signed in (non-test live API)
    if !cfg!(test) {
        if let Some(sv) = stack::fetch_sidebar_layout() {
            merge_server_value(&mut stored, &sv);
        }
    }
    *guard = Some(stored.clone());
    stored
}

fn update_layout(f: impl FnOnce(&mut StoredLayout)) {
    let cell = LAYOUT_CACHE.get_or_init(|| Mutex::new(None));
    let next = {
        let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
        let entry = guard.get_or_insert_with(load_local_file);
        f(entry);
        entry.clone()
    };
    save_local_file(&next);
}

/// Apply a live `sidebar_layout` payload pushed from Soundhouse across devices.
pub fn apply_server_layout(sv: &serde_json::Value) {
    update_layout(|l| merge_server_value(l, sv));
    notify_layout_changed();
}

/// Returns whether a hub section is expanded, preferring the account-synced `open` map
/// (checked by both UUID and slug) and falling back to `default_open`.
pub fn hub_is_open(hub_slug: &str, default_open: bool) -> bool {
    let layout = current_layout();
    if let Some(uid) = hub_uuid_for_slug(hub_slug) {
        if let Some(&b) = layout.open.get(&uid) {
            return b;
        }
    }
    if let Some(&b) = layout.open.get(hub_slug) {
        return b;
    }
    default_open
}

/// Persist and sync a hub's collapse/expand state across the signed-in account.
pub fn set_hub_open(hub_slug: &str, open: bool) {
    let slug = hub_slug.to_string();
    let uid = hub_uuid_for_slug(hub_slug);
    update_layout(|l| {
        l.open.insert(slug.clone(), open);
        if let Some(ref u) = uid {
            l.open.insert(u.clone(), open);
        }
    });
    if !cfg!(test) && !is_parity_mode() {
        let remote_key = uid.unwrap_or(slug);
        forma_core::spawn_bg(move || {
            let mut map = serde_json::Map::new();
            map.insert(remote_key, serde_json::Value::Bool(open));
            let _ = stack::patch_sidebar_layout(&json!({ "open": map }));
        });
    }
}

pub fn apply_saved_hub_order(hubs: &mut Vec<HubDef>) {
    let layout = current_layout();
    if !layout.order.is_empty() {
        let uuid_map = HUB_UUID_BY_SLUG
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default();
        let rank_of = |h: &HubDef| -> usize {
            if let Some(pos) = layout.order.iter().position(|x| x == &h.id) {
                return pos;
            }
            if let Some(uid) = uuid_map.get(&h.id) {
                if let Some(pos) = layout.order.iter().position(|x| x == uid) {
                    return pos;
                }
            }
            usize::MAX
        };
        hubs.sort_by_key(|h| rank_of(h));
    }
    for hub in hubs.iter_mut() {
        if let Some(saved_chs) = layout.channels.get(&hub.id) {
            apply_channel_order_to_groups(&mut hub.groups, saved_chs);
        }
    }
}

pub fn apply_saved_dm_order(dms: &mut Vec<RailItem>) {
    let layout = current_layout();
    if layout.dms.is_empty() {
        return;
    }
    let uuid_map = DM_UUID_BY_LABEL
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_default();
    let rank_of = |d: &RailItem| -> usize {
        if let Some(pos) = layout.dms.iter().position(|x| x == &d.label) {
            return pos;
        }
        if let Some(uid) = uuid_map.get(&d.label) {
            if let Some(pos) = layout.dms.iter().position(|x| x == uid) {
                return pos;
            }
        }
        usize::MAX
    };
    dms.sort_by_key(|d| rank_of(d));
}

fn apply_channel_order_to_groups(groups: &mut [ChannelGroup], order: &[String]) {
    for grp in groups.iter_mut() {
        grp.channels.sort_by_key(|ch| {
            order
                .iter()
                .position(|x| x == &ch.name)
                .unwrap_or(usize::MAX)
        });
    }
}

/// Move hub `from_id` to `to_idx` in `hubs`. Returns `true` if the order changed.
pub fn reorder_hub(hubs: &mut Vec<HubDef>, from_id: &str, to_idx: usize) -> bool {
    let Some(from_idx) = hubs.iter().position(|h| h.id == from_id) else {
        return false;
    };
    let clamped = to_idx.min(hubs.len().saturating_sub(1));
    if from_idx == clamped {
        return false;
    }
    let item = hubs.remove(from_idx);
    hubs.insert(clamped, item);

    let slugs: Vec<String> = hubs.iter().map(|h| h.id.clone()).collect();
    update_layout(|l| l.order = slugs.clone());

    if !cfg!(test) {
        let uuid_map = HUB_UUID_BY_SLUG
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default();
        let remote_order: Vec<String> = slugs
            .iter()
            .map(|s| uuid_map.get(s).cloned().unwrap_or_else(|| s.clone()))
            .collect();
        forma_core::spawn_bg(move || {
            let _ = stack::patch_sidebar_layout(&json!({ "order": remote_order }));
        });
    }
    true
}

/// Move channel `from_ch` inside `hub_id` to `to_flat_idx` (flattening across the hub's channel groups).
/// Returns `true` if the order changed.
pub fn reorder_channel(
    hubs: &mut Vec<HubDef>,
    hub_id: &str,
    from_ch: &str,
    to_flat_idx: usize,
) -> bool {
    let Some(hub) = hubs.iter_mut().find(|h| h.id == hub_id) else {
        return false;
    };
    // Build flat index table: `(group_idx, ch_idx)`
    let mut flat: Vec<(usize, usize)> = Vec::new();
    for (gi, grp) in hub.groups.iter().enumerate() {
        for ci in 0..grp.channels.len() {
            flat.push((gi, ci));
        }
    }
    if flat.len() < 2 {
        return false;
    }
    let Some(from_flat) = flat
        .iter()
        .position(|&(gi, ci)| hub.groups[gi].channels[ci].name == from_ch)
    else {
        return false;
    };
    let clamped = to_flat_idx.min(flat.len() - 1);
    if from_flat == clamped {
        return false;
    }
    let (src_g, src_c) = flat[from_flat];
    let (dst_g, dst_c) = flat[clamped];
    let ch = hub.groups[src_g].channels.remove(src_c);
    let insert_at = if src_g == dst_g {
        dst_c.min(hub.groups[dst_g].channels.len())
    } else if from_flat < clamped {
        (dst_c + 1).min(hub.groups[dst_g].channels.len())
    } else {
        dst_c.min(hub.groups[dst_g].channels.len())
    };
    hub.groups[dst_g].channels.insert(insert_at, ch);

    let ordered_names: Vec<String> = hub
        .groups
        .iter()
        .flat_map(|g| g.channels.iter().map(|c| c.name.clone()))
        .collect();
    let hub_key = hub_id.to_string();
    update_layout(|l| {
        l.channels.insert(hub_key, ordered_names);
    });
    true
}

/// Move DM conversation `from_label` to `to_idx` in `dms`. Returns `true` if the order changed.
pub fn reorder_dm(dms: &mut Vec<RailItem>, from_label: &str, to_idx: usize) -> bool {
    let Some(from_idx) = dms.iter().position(|d| d.label == from_label) else {
        return false;
    };
    let clamped = to_idx.min(dms.len().saturating_sub(1));
    if from_idx == clamped {
        return false;
    }
    let item = dms.remove(from_idx);
    dms.insert(clamped, item);

    let labels: Vec<String> = dms.iter().map(|d| d.label.clone()).collect();
    update_layout(|l| l.dms = labels.clone());

    if !cfg!(test) {
        let uuid_map = DM_UUID_BY_LABEL
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default();
        let remote_dms: Vec<String> = labels
            .iter()
            .map(|s| uuid_map.get(s).cloned().unwrap_or_else(|| s.clone()))
            .collect();
        forma_core::spawn_bg(move || {
            let _ = stack::patch_sidebar_layout(&json!({ "dms": remote_dms }));
        });
    }
    true
}

/// Next monotonic drag generation token for hold-to-arrange timers.
pub fn next_drag_gen() -> u64 {
    DRAG_GEN.fetch_add(1, Ordering::Relaxed)
}

thread_local! {
    static HOLD_CALLBACKS: std::cell::RefCell<HashMap<u64, Box<dyn FnOnce()>>> =
        std::cell::RefCell::new(HashMap::new());
}

/// Schedule a press-and-hold rearrange activation on the UI thread after `delay_ms` (default 380ms).
/// Safe for `!Send` UI signals — callback stays on the UI thread while the timer sleeps in background.
pub fn schedule_hold(gen: u64, on_fire: impl FnOnce() + 'static) {
    if cfg!(test) {
        return;
    }
    HOLD_CALLBACKS.with(|m| {
        m.borrow_mut().insert(gen, Box::new(on_fire));
    });
    forma_core::spawn_bg(move || {
        std::thread::sleep(std::time::Duration::from_millis(520));
        forma_core::post_ui_task(move || {
            let cb = HOLD_CALLBACKS.with(|m| m.borrow_mut().remove(&gen));
            if let Some(f) = cb {
                f();
            }
        });
    });
}

/// Cancel a pending hold timer callback cleanly.
pub fn cancel_hold(gen: u64) {
    HOLD_CALLBACKS.with(|m| {
        m.borrow_mut().remove(&gen);
    });
}

/// Mouse drag activation threshold in logical pixels (snappy like `list-drag.svelte.ts`,
/// while still ignoring tiny 1–4px pointer jitter on regular clicks).
pub const DRAG_THRESHOLD_PX: f32 = 5.0;

/// Instant DM rail mouse drag threshold matching `list-drag.svelte.ts` (`MOUSE_PX = 4`).
pub const DM_DRAG_THRESHOLD_PX: f32 = 4.0;

/// Helper: compute target index from viewport Y delta and slot step height (fallback when layout rects are absent).
pub fn target_index_from_drag(orig_idx: usize, start_y: f32, cur_y: f32, step_px: f32, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let delta_slots = ((cur_y - start_y) / step_px.max(12.0)).round() as isize;
    (orig_idx as isize + delta_slots).clamp(0, (len - 1) as isize) as usize
}

/// Exact `list-drag.svelte.ts:109-112` midpoint hit-testing against real rendered slot rects.
/// Counts how many OTHER slots have vertical midpoint strictly above `center_y`.
pub fn target_index_from_slot_rects(
    rects: &[(f32, f32)],
    orig_idx: usize,
    center_y: f32,
) -> usize {
    if rects.is_empty() {
        return 0;
    }
    let mut target = 0usize;
    for (i, &(top, bottom)) in rects.iter().enumerate() {
        if i == orig_idx {
            continue;
        }
        if (top + bottom) * 0.5 < center_y {
            target += 1;
        }
    }
    target.min(rects.len().saturating_sub(1))
}

/// Geometry-aware target index calculation: uses live rendered slot midpoints (matching `list-drag.svelte.ts`),
/// seamlessly handling both stable lists (DMs, channels with category headers) AND lists that collapse
/// on drag start (expanded hubs collapsing when `arranging_hubs` activates).
pub fn target_index_for_drag(
    rects: &[(f32, f32)],
    orig_idx: usize,
    start_y: f32,
    cur_y: f32,
    step_px: f32,
    len: usize,
) -> usize {
    if rects.len() == len && orig_idx < rects.len() {
        let (top, bottom) = rects[orig_idx];
        let orig_mid = (top + bottom) * 0.5;
        let h = (bottom - top).max(12.0);
        let center_y = if (start_y - orig_mid).abs() <= h * 1.25 {
            orig_mid + (cur_y - start_y)
        } else {
            // Layout shifted above this item (e.g. expanded hubs collapsed): track cursor directly.
            cur_y
        };
        return target_index_from_slot_rects(rects, orig_idx, center_y);
    }
    target_index_from_drag(orig_idx, start_y, cur_y, step_px, len)
}

/// Visual vertical translation for the dragged item so the grabbed point stays glued under the cursor,
/// even if expanded hubs above it collapsed on drag start.
pub fn drag_translate_y(cap_rect: Option<(f32, f32)>, start_y: f32, cur_y: f32) -> f32 {
    if let Some((top, bottom)) = cap_rect {
        let mid = (top + bottom) * 0.5;
        let h = (bottom - top).max(12.0);
        if (start_y - mid).abs() <= h * 1.25 {
            return cur_y - start_y;
        }
        return cur_y - mid;
    }
    cur_y - start_y
}

/// Helper: flat index of a channel inside a hub's groups.
pub fn channel_flat_index(groups: &[ChannelGroup], ch_name: &str) -> usize {
    let mut idx = 0usize;
    for grp in groups {
        for ch in &grp.channels {
            if ch.name == ch_name {
                return idx;
            }
            idx += 1;
        }
    }
    0
}

/// Helper: total channel count across all groups in a hub.
pub fn channel_flat_count(groups: &[ChannelGroup]) -> usize {
    groups.iter().map(|g| g.channels.len()).sum()
}

#[cfg(test)]
pub fn reset_for_tests() {
    if let Ok(mut g) = LAYOUT_CACHE.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(StoredLayout::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hub_collapse_state_syncs_by_slug_and_uuid() {
        reset_for_tests();
        register_hub_uuid("tawks", "hub-uuid-1");
        assert!(hub_is_open("tawks", true));
        assert!(!hub_is_open("tawks", false));

        set_hub_open("tawks", false);
        assert!(!hub_is_open("tawks", true));

        // Incoming Soundhouse `sidebar_layout` event keyed by UUID updates Forma state
        apply_server_layout(&json!({
            "open": { "hub-uuid-1": true, "hockey": false }
        }));
        assert!(hub_is_open("tawks", false));
        assert!(!hub_is_open("hockey", true));
        reset_for_tests();
    }
}
