pub mod layout;
pub mod reactive;
pub mod style;
pub mod tree;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub use layout::{
    compute_layout, wrap_input_lines, wrap_text, ApproxTextMeasurer, InputVisualLine, Rect,
    TextMeasurer,
};
pub use reactive::{
    batch, create_effect, create_memo, create_scope, create_signal, dispose_scope, forma_assign,
    on_cleanup, provide_context, reset_runtime, use_context, with_scope, Memo, Prop, ScopeId,
    Signal,
};
pub use style::{
    accent_tokens_dark, parse_accent_hex, resolve_token, wcag_contrast, Align, Color,
    ComputedStyle, Corners, Edges, EnterAnim, FontFamily, FxKind, Justify, LoopAnim, Overflow,
    Size, StylePatch, StyleRule, StyleSheet, VariantBlock,
};
pub use tree::{
    active_channel_accent, clear_composer_key_handler, clear_key_capture_handler,
    clear_scoped_key_handler, el_button, el_canvas, el_col, el_icon, el_image, el_input,
    el_overlay, el_popover, el_row, el_scroll, el_slot, el_stack, el_text, focus_first_input,
    has_key_capture_handler, mount_for, mount_if, reset_ui,
    scroll_active_overlay_variant_into_view, set_active_channel_accent, set_composer_key_handler,
    set_global_key_handler, set_key_capture_handler, set_reduced_motion, set_scoped_key_handler,
    trigger_confetti, trigger_fireworks, with_ui, CursorIcon, InputState, KeyAction, NodeId,
    NodeKind, Particle, PointerEventKind, UiNode, UiTree,
};

type UiTask = Box<dyn FnOnce() + Send + 'static>;
type WakerFn = Arc<dyn Fn() + Send + Sync + 'static>;

static UI_QUEUE: OnceLock<Mutex<VecDeque<UiTask>>> = OnceLock::new();
static UI_WAKER: OnceLock<Mutex<Option<WakerFn>>> = OnceLock::new();
static CLIPBOARD_MEM: OnceLock<Mutex<String>> = OnceLock::new();
static CANVAS_ASPECTS: OnceLock<Mutex<std::collections::HashMap<String, f32>>> = OnceLock::new();

static CANVAS_BUFFERS: OnceLock<
    Mutex<std::collections::HashMap<String, (u64, u32, u32, Arc<Vec<u8>>)>>,
> = OnceLock::new();
static CANVAS_YUV_BUFFERS: OnceLock<Mutex<std::collections::HashMap<String, YuvFrame>>> =
    OnceLock::new();
static CANVAS_LAST_SEEN: OnceLock<Mutex<std::collections::HashMap<String, std::time::Instant>>> =
    OnceLock::new();
static CANVAS_BUF_POOL: OnceLock<Mutex<Vec<Vec<u8>>>> = OnceLock::new();
static CANVAS_DIRTY: AtomicBool = AtomicBool::new(false);

/// Planar I420 YUV video frame backed by pooled `Arc<Vec<u8>>` buffers so 1080p60 video
/// uploads directly to dedicated `R8Unorm` GPU textures (3.1 MB vs 8.3 MB RGBA, zero CPU conversion).
#[derive(Clone, Debug)]
pub struct YuvFrame {
    pub version: u64,
    pub w: u32,
    pub h: u32,
    pub y_stride: u32,
    pub u_stride: u32,
    pub v_stride: u32,
    pub y: Arc<Vec<u8>>,
    pub u: Arc<Vec<u8>>,
    pub v: Arc<Vec<u8>>,
}
static VIEWPORT_W: AtomicU32 = AtomicU32::new(1280);
static VIEWPORT_H: AtomicU32 = AtomicU32::new(720);
static ACTIVE_BG_TASKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Number of background tasks currently running via `spawn_bg`.
/// Used by the headless parity harness as a true readiness barrier.
pub fn active_bg_count() -> usize {
    ACTIVE_BG_TASKS.load(Ordering::SeqCst)
}

type ParityNavFn = Rc<dyn Fn(&str, &[String]) -> Result<String, String>>;

thread_local! {
    static PARITY_NAVIGATOR: RefCell<Option<ParityNavFn>> = RefCell::new(None);
}

/// Register the app's URL/step navigator for `FORMA_PARITY_PORT` headless automation.
pub fn set_parity_navigator(f: impl Fn(&str, &[String]) -> Result<String, String> + 'static) {
    PARITY_NAVIGATOR.with(|slot| *slot.borrow_mut() = Some(Rc::new(f)));
}

/// Invoke the registered parity navigator on the UI thread.
pub fn invoke_parity_navigate(href: &str, steps: &[String]) -> Result<String, String> {
    let nav = PARITY_NAVIGATOR.with(|slot| slot.borrow().clone());
    match nav {
        Some(f) => f(href, steps),
        None => Err("no parity navigator registered".into()),
    }
}

/// Tailwind `md:` breakpoint (`768px`) used by Tawks for mobile vs desktop responsive layout.
pub const MOBILE_BREAKPOINT_PX: f32 = 768.0;

thread_local! {
    static VIEWPORT_LISTENERS: RefCell<Vec<Rc<dyn Fn(f32, f32)>>> = RefCell::new(Vec::new());
    static FRAME_SYNC_HOOKS: RefCell<Vec<Rc<dyn Fn(&UiTree, f32, f32)>>> = RefCell::new(Vec::new());
}

/// Register a UI-thread hook invoked once per rendered frame after layout, with the laid-out `UiTree`
/// and logical viewport `(width, height)` (used to sync native platform subviews like `WKWebView`).
pub fn register_frame_sync(f: impl Fn(&UiTree, f32, f32) + 'static) {
    FRAME_SYNC_HOOKS.with(|hooks| hooks.borrow_mut().push(Rc::new(f)));
}

/// Invoke all registered per-frame layout sync hooks.
pub fn run_frame_sync(tree: &UiTree, logical_w: f32, logical_h: f32) {
    let hooks: Vec<Rc<dyn Fn(&UiTree, f32, f32)>> =
        FRAME_SYNC_HOOKS.with(|h| h.borrow().clone());
    for cb in hooks {
        cb(tree, logical_w, logical_h);
    }
}

/// Update the active logical viewport size and notify any registered responsive UI listeners.
pub fn set_viewport_size(w: f32, h: f32) {
    let wi = w.max(1.0).round() as u32;
    let hi = h.max(1.0).round() as u32;
    let prev_w = VIEWPORT_W.swap(wi, Ordering::SeqCst);
    let prev_h = VIEWPORT_H.swap(hi, Ordering::SeqCst);
    if prev_w != wi || prev_h != hi {
        let listeners: Vec<Rc<dyn Fn(f32, f32)>> =
            VIEWPORT_LISTENERS.with(|l| l.borrow().clone());
        if !listeners.is_empty() {
            batch(|| {
                for cb in listeners {
                    cb(wi as f32, hi as f32);
                }
            });
        }
    }
}

/// Current logical viewport `(width, height)`.
pub fn viewport_size() -> (f32, f32) {
    (
        VIEWPORT_W.load(Ordering::SeqCst) as f32,
        VIEWPORT_H.load(Ordering::SeqCst) as f32,
    )
}

/// Returns `true` when the active logical viewport is narrower than `768px` (phone/mobile mode).
pub fn is_mobile_viewport() -> bool {
    viewport_size().0 < MOBILE_BREAKPOINT_PX
}

/// Latest viewport-space pointer position `(x, y)` in logical pixels.
pub fn pointer_pos() -> (f32, f32) {
    with_ui(|ui| ui.last_pointer)
}

/// Visually translate the active pointer-captured node (or its nearest ancestor with `target_class`)
/// along Y during drag-and-drop without changing layout geometry.
pub fn set_pointer_capture_translate_y(target_class: Option<&str>, dy: f32) {
    with_ui(|ui| ui.set_pointer_capture_translate_y(target_class, dy));
}

/// Elevate or clear the active pointer-captured drag node (and any sibling shifts).
pub fn set_pointer_capture_drag_active(target_class: Option<&str>, active: bool) {
    with_ui(|ui| ui.set_pointer_capture_drag_active(target_class, active));
}

/// Smoothly shift non-dragged siblings matching `class` by `±shift_px` to open a drop gap.
pub fn set_drag_sibling_shifts(
    class: &str,
    scope_class: Option<&str>,
    orig_idx: usize,
    target_idx: usize,
    shift_px: f32,
) {
    with_ui(|ui| ui.set_drag_sibling_shifts(class, scope_class, orig_idx, target_idx, shift_px));
}

/// Clear all active drag sibling shifts immediately.
pub fn clear_drag_sibling_shifts() {
    with_ui(|ui| ui.clear_drag_sibling_shifts());
}

/// Returns `(top, bottom)` in viewport logical pixels for the active pointer-captured node
/// (or its nearest ancestor with `target_class`).
pub fn pointer_capture_rect(target_class: Option<&str>) -> Option<(f32, f32)> {
    with_ui(|ui| ui.pointer_capture_rect(target_class))
}

/// Collect `(top, bottom)` viewport rects in visual order for every visible node with `class`.
pub fn slot_rects_for_class(class: &str, scope_class: Option<&str>) -> Vec<(f32, f32)> {
    with_ui(|ui| ui.slot_rects_for_class(class, scope_class))
}

/// Register a UI-thread listener invoked whenever the logical viewport size changes.
/// Automatically unregisters when the enclosing reactive owner scope is disposed.
pub fn on_viewport_resize(f: impl Fn(f32, f32) + 'static) {
    let listener: Rc<dyn Fn(f32, f32)> = Rc::new(f);
    let weak = Rc::downgrade(&listener);
    VIEWPORT_LISTENERS.with(|l| l.borrow_mut().push(listener));
    on_cleanup(move || {
        VIEWPORT_LISTENERS.with(|l| {
            l.borrow_mut().retain(|cb| !std::ptr::eq(Rc::as_ptr(cb), weak.as_ptr()));
        });
    });
}

/// Number of currently registered viewport resize listeners (for leak tests).
pub fn viewport_listener_count() -> usize {
    VIEWPORT_LISTENERS.with(|l| l.borrow().len())
}

/// Clear UI-thread viewport listeners (called automatically by `reset_ui()`).
pub fn clear_viewport_listeners() {
    VIEWPORT_LISTENERS.with(|l| l.borrow_mut().clear());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowCommand {
    Minimize,
    ToggleMaximize,
    SetFullscreen(bool),
    SetPipWindow(bool),
    Close,
    ForceQuit,
    ShowAndFocus,
    Hide,
    RequestAttention,
    StartDrag,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PipControlsState {
    pub is_playing: bool,
    pub is_muted: bool,
    pub volume: f32,
    pub can_step: bool,
    pub label: String,
    /// `"live" | "music" | "stream" | "inline"`
    pub source_kind: String,
    /// Whether the user has TV remote control permissions (source / power / music skip).
    pub has_remote: bool,
    /// Optional quick switch label.
    pub opposite_side_label: Option<String>,
    /// Optional sub-label (e.g. `"· user"` when watching someone else's media).
    pub sub_label: String,
    /// Optional inline video seek fraction (`0.0..=1.0`).
    pub seek_frac: Option<f32>,
    /// Optional live video stats overlay rows `(key, value)`.
    pub stats_rows: Vec<(String, String)>,
}

impl Default for PipControlsState {
    fn default() -> Self {
        Self {
            is_playing: true,
            is_muted: false,
            volume: 1.0,
            can_step: false,
            label: String::new(),
            source_kind: "stream".to_string(),
            has_remote: false,
            opposite_side_label: None,
            sub_label: String::new(),
            seek_frac: None,
            stats_rows: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PipControlAction {
    PlayPause,
    MuteToggle,
    SetVolume(f32),
    Prev,
    Next,
    SeekBack15,
    SeekFwd15,
    Skip,
    SwitchSide,
    OpenSource,
    AddSong,
    PowerOff,
    ToggleStats,
    ToggleFullscreen,
    Seek(f32),
    ReturnToMain,
}

static WINDOW_COMMANDS: OnceLock<Mutex<Vec<WindowCommand>>> = OnceLock::new();
static WINDOW_ICON_RGBA: OnceLock<Mutex<Option<(Vec<u8>, u32, u32)>>> = OnceLock::new();
static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(false);
static START_HIDDEN: AtomicBool = AtomicBool::new(false);
static PIP_OPEN: AtomicBool = AtomicBool::new(false);
static PIP_CONFIG: OnceLock<Mutex<(String, String)>> = OnceLock::new();
static PIP_CONTROLS: OnceLock<Mutex<PipControlsState>> = OnceLock::new();
static PIP_STATE_LISTENER: OnceLock<Mutex<Option<Arc<dyn Fn(bool) + Send + Sync>>>> =
    OnceLock::new();
static PIP_ACTION_HANDLER: OnceLock<Mutex<Option<Arc<dyn Fn(PipControlAction) + Send + Sync>>>> =
    OnceLock::new();

pub fn set_window_icon_rgba(rgba: Vec<u8>, width: u32, height: u32) {
    if let Ok(mut g) = WINDOW_ICON_RGBA.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some((rgba, width, height));
    }
}

pub fn window_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    WINDOW_ICON_RGBA
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
}

pub fn set_pip_controls_state(state: PipControlsState) {
    if let Ok(mut g) = PIP_CONTROLS
        .get_or_init(|| Mutex::new(PipControlsState::default()))
        .lock()
    {
        *g = state;
    }
    CANVAS_DIRTY.store(true, Ordering::SeqCst);
    if let Some(waker) = UI_WAKER.get_or_init(|| Mutex::new(None)).lock().ok().and_then(|g| g.clone()) {
        waker();
    }
}

pub fn pip_controls_state() -> PipControlsState {
    PIP_CONTROLS
        .get_or_init(|| Mutex::new(PipControlsState::default()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn set_pip_action_handler(cb: impl Fn(PipControlAction) + Send + Sync + 'static) {
    if let Ok(mut g) = PIP_ACTION_HANDLER.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(Arc::new(cb));
    }
}

pub fn dispatch_pip_action(action: PipControlAction) {
    if let Some(cb) = PIP_ACTION_HANDLER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
    {
        cb(action);
    }
}

pub fn open_pip_window(canvas_key: impl Into<String>, title: impl Into<String>) {
    if let Ok(mut g) = PIP_CONFIG
        .get_or_init(|| Mutex::new(("lobby-video-surface".into(), "Tawks PiP".into())))
        .lock()
    {
        *g = (canvas_key.into(), title.into());
    }
    PIP_OPEN.store(true, Ordering::SeqCst);
    request_window_command(WindowCommand::SetPipWindow(true));
}

pub fn close_pip_window() {
    PIP_OPEN.store(false, Ordering::SeqCst);
    request_window_command(WindowCommand::SetPipWindow(false));
}

pub fn is_pip_window_open() -> bool {
    PIP_OPEN.load(Ordering::Relaxed)
}

pub fn pip_window_config() -> (String, String) {
    PIP_CONFIG
        .get_or_init(|| Mutex::new(("lobby-video-surface".into(), "Tawks PiP".into())))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| ("lobby-video-surface".into(), "Tawks PiP".into()))
}

pub fn set_pip_state_listener(cb: impl Fn(bool) + Send + Sync + 'static) {
    if let Ok(mut g) = PIP_STATE_LISTENER.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(Arc::new(cb));
    }
}

pub fn set_pip_window_open_state(open: bool) {
    let prev = PIP_OPEN.swap(open, Ordering::SeqCst);
    if prev != open {
        if let Some(cb) = PIP_STATE_LISTENER
            .get_or_init(|| Mutex::new(None))
            .lock()
            .ok()
            .and_then(|g| g.clone())
        {
            cb(open);
        }
    }
}

pub fn set_close_to_tray(enabled: bool) {
    CLOSE_TO_TRAY.store(enabled, Ordering::Relaxed);
}

pub fn close_to_tray_enabled() -> bool {
    CLOSE_TO_TRAY.load(Ordering::Relaxed)
}

pub fn set_start_hidden(hidden: bool) {
    START_HIDDEN.store(hidden, Ordering::Relaxed);
}

pub fn start_hidden_enabled() -> bool {
    START_HIDDEN.load(Ordering::Relaxed)
}

pub fn request_window_command(cmd: WindowCommand) {
    if let Ok(mut q) = WINDOW_COMMANDS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        q.push(cmd);
    }
    if let Some(waker) = UI_WAKER.get_or_init(|| Mutex::new(None)).lock().ok().and_then(|g| g.clone()) {
        waker();
    }
}

pub fn toggle_window_maximize() {
    request_window_command(WindowCommand::ToggleMaximize);
}

pub fn set_window_fullscreen(fullscreen: bool) {
    request_window_command(WindowCommand::SetFullscreen(fullscreen));
}

pub fn show_and_focus_window() {
    request_window_command(WindowCommand::ShowAndFocus);
}

pub fn hide_window() {
    request_window_command(WindowCommand::Hide);
}

pub fn request_window_attention() {
    request_window_command(WindowCommand::RequestAttention);
}

pub fn quit_app() {
    request_window_command(WindowCommand::ForceQuit);
}

pub fn take_window_commands() -> Vec<WindowCommand> {
    WINDOW_COMMANDS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}

/// Returns `true` if any GPU `Canvas` surface was updated since the last check.
pub fn take_canvas_dirty() -> bool {
    CANVAS_DIRTY.swap(false, Ordering::SeqCst)
}

/// Checkout a recycled byte buffer of length `len` for high-frequency video/canvas frames,
/// avoiding 8 MB+ `mmap`/`munmap` page-fault churn on macOS at 1080p 60fps.
pub fn take_canvas_buffer(len: usize) -> Vec<u8> {
    if len == 0 {
        return Vec::new();
    }
    if let Ok(mut pool) = CANVAS_BUF_POOL.get_or_init(|| Mutex::new(Vec::new())).lock() {
        if let Some(idx) = pool.iter().position(|v| v.capacity() >= len && v.capacity() <= len * 2) {
            let mut v = pool.swap_remove(idx);
            v.resize(len, 0);
            return v;
        }
    }
    vec![0u8; len]
}

/// Return a finished `Arc<Vec<u8>>` canvas buffer to the reuse pool if we hold the sole reference.
pub fn recycle_canvas_buffer(buf: Arc<Vec<u8>>) {
    if buf.capacity() < 64 * 1024 {
        return;
    }
    if let Ok(v) = Arc::try_unwrap(buf) {
        if let Ok(mut pool) = CANVAS_BUF_POOL.get_or_init(|| Mutex::new(Vec::new())).lock() {
            if pool.len() < 12 {
                pool.push(v);
            }
        }
    }
}

/// Mark a named `Canvas` surface as currently mounted & visible on screen.
pub fn mark_canvas_visible(key: &str) {
    if let Ok(mut g) = CANVAS_LAST_SEEN
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
        .lock()
    {
        g.insert(key.to_string(), std::time::Instant::now());
    }
}

/// Returns `true` if `key` was drawn on screen within the last 1500ms (used to skip off-screen
/// 1080p60 video conversion & wakeups when the user navigates away to Chat/Settings without
/// ever deadlocking against background animation wake intervals).
pub fn is_canvas_recently_visible(key: &str) -> bool {
    CANVAS_LAST_SEEN
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
        .lock()
        .ok()
        .and_then(|g| g.get(key).copied())
        .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(1500))
}

/// Request an immediate redraw of the UI/canvas frame (used by native subviews such as WKWebView
/// when opening asynchronously so frame-sync callbacks run without waiting for mouse motion).
pub fn request_redraw() {
    if !CANVAS_DIRTY.swap(true, Ordering::SeqCst) {
        if let Ok(guard) = ui_waker().lock() {
            if let Some(wake) = guard.as_ref() {
                wake();
            }
        }
    }
}

/// Push a fresh planar I420 YUV video frame to a named GPU `Canvas` surface and coalesce renderer wakeup.
#[allow(clippy::too_many_arguments)]
pub fn update_canvas_yuv(
    key: impl Into<String>,
    w: u32,
    h: u32,
    y_stride: u32,
    u_stride: u32,
    v_stride: u32,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
) {
    if w < 2 || h < 2 || y_stride < w || u_stride < (w / 2) || v_stride < (w / 2) {
        return;
    }
    let k = key.into();
    let mut evicted: Option<YuvFrame> = None;
    let map = CANVAS_YUV_BUFFERS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Ok(mut g) = map.lock() {
        let next_ver = g.get(&k).map(|f| f.version.wrapping_add(1)).unwrap_or(1);
        evicted = g.insert(
            k,
            YuvFrame {
                version: next_ver,
                w,
                h,
                y_stride,
                u_stride,
                v_stride,
                y: Arc::new(y),
                u: Arc::new(u),
                v: Arc::new(v),
            },
        );
    }
    if let Some(old) = evicted {
        recycle_canvas_buffer(old.y);
        recycle_canvas_buffer(old.u);
        recycle_canvas_buffer(old.v);
    }
    // Coalesce wakeups: only post an event-loop wake when transitioning clean -> dirty!
    if !CANVAS_DIRTY.swap(true, Ordering::SeqCst) {
        if let Ok(guard) = ui_waker().lock() {
            if let Some(wake) = guard.as_ref() {
                wake();
            }
        }
    }
}

/// Zero-copy read of the latest planar I420 `YuvFrame` for a named GPU `Canvas` surface.
pub fn read_canvas_yuv(key: &str) -> Option<YuvFrame> {
    CANVAS_YUV_BUFFERS
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
        .lock()
        .ok()?
        .get(key)
        .cloned()
}

/// Remove any planar YUV video frame for `key` (e.g. when returning to an RGBA poster/studio preview).
pub fn clear_canvas_yuv(key: &str) {
    let evicted = CANVAS_YUV_BUFFERS
        .get_or_init(|| Mutex::new(std::collections::HashMap::new()))
        .lock()
        .ok()
        .and_then(|mut g| g.remove(key));
    if let Some(old) = evicted {
        recycle_canvas_buffer(old.y);
        recycle_canvas_buffer(old.u);
        recycle_canvas_buffer(old.v);
    }
}

/// Push a fresh RGBA8 frame (`rgba.len() == w * h * 4`) to a named GPU `Canvas` surface and coalesce renderer wakeup.
pub fn update_canvas_rgba(key: impl Into<String>, w: u32, h: u32, rgba: Vec<u8>) {
    if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
        return;
    }
    let k = key.into();
    clear_canvas_yuv(&k);
    let mut evicted: Option<Arc<Vec<u8>>> = None;
    let map = CANVAS_BUFFERS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Ok(mut g) = map.lock() {
        let next_ver = g.get(&k).map(|(v, ..)| v.wrapping_add(1)).unwrap_or(1);
        if let Some((_, _, _, old_arc)) = g.insert(k, (next_ver, w, h, Arc::new(rgba))) {
            evicted = Some(old_arc);
        }
    }
    if let Some(old_arc) = evicted {
        recycle_canvas_buffer(old_arc);
    }
    // Coalesce wakeups: only post an event-loop wake when transitioning clean -> dirty!
    if !CANVAS_DIRTY.swap(true, Ordering::SeqCst) {
        if let Ok(guard) = ui_waker().lock() {
            if let Some(wake) = guard.as_ref() {
                wake();
            }
        }
    }
}

/// Override the display aspect ratio (width / height) of a named GPU `Canvas` surface.
/// Used for non-square pixel framebuffers (e.g. N64 640x240 displayed at 4:3).
pub fn set_canvas_display_aspect(key: impl Into<String>, aspect: f32) {
    if !aspect.is_finite() || aspect <= 0.1 {
        return;
    }
    let map = CANVAS_ASPECTS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Ok(mut g) = map.lock() {
        g.insert(key.into(), aspect);
    }
}

/// Read any explicit display aspect ratio override for a named GPU `Canvas` surface.
pub fn read_canvas_display_aspect(key: &str) -> Option<f32> {
    let map = CANVAS_ASPECTS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    map.lock().ok()?.get(key).copied()
}

/// Zero-copy read of the latest `(version, width, height, Arc<Vec<u8>>)` for a named GPU `Canvas` surface.
pub fn read_canvas_rgba_arc(key: &str) -> Option<(u64, u32, u32, Arc<Vec<u8>>)> {
    let map = CANVAS_BUFFERS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    map.lock().ok()?.get(key).cloned()
}

/// Read the latest `(version, width, height, rgba)` for a named GPU `Canvas` surface.
pub fn read_canvas_rgba(key: &str) -> Option<(u64, u32, u32, Vec<u8>)> {
    let (ver, w, h, arc) = read_canvas_rgba_arc(key)?;
    Some((ver, w, h, (*arc).clone()))
}

/// Write UTF-8 text to the OS clipboard (macOS `pbcopy`, Windows `clip`, Linux `wl-copy`/`xclip`/`xsel` + in-process fallback).
pub fn write_clipboard(text: &str) {
    if let Ok(mut m) = CLIPBOARD_MEM.get_or_init(|| Mutex::new(String::new())).lock() {
        *m = text.to_string();
    }
    if cfg!(test) {
        return;
    }
    let owned = text.to_string();
    spawn_bg(move || {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let try_cmd = |prog: &str, args: &[&str]| -> bool {
            if let Ok(mut child) = Command::new(prog)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(owned.as_bytes());
                }
                return child.wait().map(|s| s.success()).unwrap_or(false);
            }
            false
        };
        if cfg!(target_os = "macos") {
            let _ = try_cmd("pbcopy", &[]);
        } else if cfg!(target_os = "windows") {
            let _ = try_cmd("clip", &[]);
        } else if !try_cmd("wl-copy", &[]) && !try_cmd("xclip", &["-selection", "clipboard"]) {
            let _ = try_cmd("xsel", &["--clipboard", "--input"]);
        }
    });
}

/// Read UTF-8 text from the OS clipboard (macOS `pbpaste`, Windows PowerShell, Linux `wl-paste`/`xclip`/`xsel` + in-process fallback).
pub fn read_clipboard() -> String {
    if !cfg!(test) {
        use std::process::Command;
        let try_read = |prog: &str, args: &[&str]| -> Option<String> {
            let out = Command::new(prog).args(args).output().ok()?;
            if !out.status.success() {
                return None;
            }
            let s = String::from_utf8(out.stdout).ok()?;
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        };
        if cfg!(target_os = "macos") {
            if let Some(s) = try_read("pbpaste", &[]) {
                return s;
            }
        } else if cfg!(target_os = "windows") {
            if let Some(s) = try_read("powershell", &["-NoProfile", "-Command", "Get-Clipboard -Raw"]) {
                return s.trim_end_matches(['\r', '\n']).to_string();
            }
        } else {
            if let Some(s) = try_read("wl-paste", &["--no-newline"]) {
                return s;
            }
            if let Some(s) = try_read("xclip", &["-o", "-selection", "clipboard"]) {
                return s;
            }
            if let Some(s) = try_read("xsel", &["--clipboard", "--output"]) {
                return s;
            }
        }
    }
    CLIPBOARD_MEM
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

fn ui_queue() -> &'static Mutex<VecDeque<UiTask>> {
    UI_QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn ui_waker() -> &'static Mutex<Option<WakerFn>> {
    UI_WAKER.get_or_init(|| Mutex::new(None))
}

/// Register the renderer's event-loop wakeup callback so background threads can wake the UI loop.
pub fn set_ui_waker(waker: WakerFn) {
    if let Ok(mut guard) = ui_waker().lock() {
        *guard = Some(waker);
    }
}

/// Post a closure from ANY background thread to run safely on the main UI thread inside `batch(...)`.
pub fn post_ui_task(task: impl FnOnce() + Send + 'static) {
    if let Ok(mut q) = ui_queue().lock() {
        q.push_back(Box::new(task));
    }
    if let Ok(guard) = ui_waker().lock() {
        if let Some(wake) = guard.as_ref() {
            wake();
        }
    }
}

/// Discard any queued UI tasks without running them (used by `reset_ui()` between tests).
pub fn clear_ui_tasks() {
    if let Ok(mut q) = ui_queue().lock() {
        q.clear();
    }
}

/// Drain and execute all queued background UI tasks on the UI thread.
/// Returns `true` if at least one task ran.
pub fn drain_ui_tasks() -> bool {
    let tasks: Vec<UiTask> = {
        let Ok(mut q) = ui_queue().lock() else {
            return false;
        };
        if q.is_empty() {
            return false;
        }
        q.drain(..).collect()
    };
    batch(|| {
        for task in tasks {
            task();
        }
    });
    true
}

/// Spawn a non-blocking background worker thread, tracking its lifetime in `active_bg_count()`.
pub fn spawn_bg(task: impl FnOnce() + Send + 'static) {
    ACTIVE_BG_TASKS.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        struct BgGuard;
        impl Drop for BgGuard {
            fn drop(&mut self) {
                ACTIVE_BG_TASKS.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let _guard = BgGuard;
        task();
    });
}

// ── Physical Key, Pointer, and Game Input Tracking ──

static HELD_PHYSICAL_KEYS: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
static TEXT_INPUT_FOCUSED: AtomicBool = AtomicBool::new(false);
static WINDOW_FOCUSED: AtomicBool = AtomicBool::new(true);
static REDUCED_MOTION_GLOBAL: AtomicBool = AtomicBool::new(false);
static POINTER_STATE: OnceLock<Mutex<(f32, f32, bool, bool)>> = OnceLock::new();
static PHYSICAL_KEY_CAPTURE: OnceLock<Mutex<Option<Box<dyn FnMut(&str) -> bool + Send + 'static>>>> =
    OnceLock::new();

pub fn record_physical_key(code: &str, pressed: bool) {
    if let Ok(mut set) = HELD_PHYSICAL_KEYS
        .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
        .lock()
    {
        if pressed {
            set.insert(code.to_string());
        } else {
            set.remove(code);
        }
    }
}

pub fn clear_held_physical_keys() {
    if let Ok(mut set) = HELD_PHYSICAL_KEYS
        .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
        .lock()
    {
        set.clear();
    }
}

static SHIFT_HELD: AtomicBool = AtomicBool::new(false);

pub fn set_shift_held(held: bool) {
    SHIFT_HELD.store(held, Ordering::Relaxed);
}

/// True while either Shift modifier key is held (used by Shift-to-skip confirmation dialogs).
pub fn is_shift_held() -> bool {
    SHIFT_HELD.load(Ordering::Relaxed)
        || is_physical_key_held("ShiftLeft")
        || is_physical_key_held("ShiftRight")
}

pub fn is_physical_key_held(code: &str) -> bool {
    HELD_PHYSICAL_KEYS
        .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
        .lock()
        .map(|s| s.contains(code))
        .unwrap_or(false)
}

pub fn held_physical_keys() -> Vec<String> {
    HELD_PHYSICAL_KEYS
        .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
        .lock()
        .map(|s| s.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn set_text_input_focused(focused: bool) {
    TEXT_INPUT_FOCUSED.store(focused, Ordering::Relaxed);
}

pub fn is_text_input_focused() -> bool {
    TEXT_INPUT_FOCUSED.load(Ordering::Relaxed)
}

/// Returns the current character-index caret of the focused `Input`, if any.
pub fn focused_input_caret() -> Option<usize> {
    with_ui(|ui| ui.focused_input_caret())
}

/// Replace `[start_char..end_char]` in the focused `Input` with `replacement` and sync its bound signal.
pub fn replace_focused_input_range(start_char: usize, end_char: usize, replacement: &str) -> bool {
    let cb = with_ui(|ui| ui.replace_focused_input_range(start_char, end_char, replacement));
    if let Some(f) = cb {
        f();
        true
    } else {
        false
    }
}

/// Wrap/unwrap the focused `Input`'s selection in markdown `marker` (`**`, `*`, `` ` ``, `~~`).
pub fn wrap_focused_input_selection(marker: &str) -> bool {
    let cb = with_ui(|ui| ui.wrap_focused_input_selection(marker));
    if let Some(f) = cb {
        f();
        true
    } else {
        false
    }
}

/// Focus the first visible `Input` node inside a container matching `class_name` (e.g. `"ChatPane::edit_input"`).
pub fn focus_input_with_class(class_name: &str) -> bool {
    with_ui(|ui| {
        let found = ui
            .nodes
            .iter()
            .find(|(_, n)| {
                matches!(n.kind, NodeKind::Input(_)) && n.classes.iter().any(|c| *c == class_name)
            })
            .map(|(id, _)| id);
        if let Some(id) = found {
            ui.set_focus(Some(id));
            if let Some(n) = ui.nodes.get_mut(id) {
                if let NodeKind::Input(st) = &mut n.kind {
                    st.caret = st.value.chars().count();
                    st.selection_anchor = None;
                }
            }
            true
        } else {
            false
        }
    })
}

pub fn set_window_focused(focused: bool) {
    WINDOW_FOCUSED.store(focused, Ordering::Relaxed);
}

pub fn is_window_focused() -> bool {
    WINDOW_FOCUSED.load(Ordering::Relaxed)
}

pub(crate) fn store_reduced_motion_global(enabled: bool) {
    REDUCED_MOTION_GLOBAL.store(enabled, Ordering::Relaxed);
}

/// Lock-free read of Performance Mode / reduced motion (safe from background animation threads).
pub fn is_reduced_motion() -> bool {
    REDUCED_MOTION_GLOBAL.load(Ordering::Relaxed)
}

pub fn record_pointer_pos(x: f32, y: f32) {
    if let Ok(mut p) = POINTER_STATE.get_or_init(|| Mutex::new((0.0, 0.0, false, false))).lock() {
        p.0 = x;
        p.1 = y;
    }
}

pub fn record_mouse_button(right: bool, down: bool) {
    if let Ok(mut p) = POINTER_STATE.get_or_init(|| Mutex::new((0.0, 0.0, false, false))).lock() {
        if right {
            p.3 = down;
        } else {
            p.2 = down;
        }
    }
}

/// Returns `(logical_x, logical_y, left_down, right_down)`.
pub fn pointer_state() -> (f32, f32, bool, bool) {
    POINTER_STATE
        .get_or_init(|| Mutex::new((0.0, 0.0, false, false)))
        .lock()
        .map(|p| *p)
        .unwrap_or((0.0, 0.0, false, false))
}

pub fn set_physical_key_capture(handler: impl FnMut(&str) -> bool + Send + 'static) {
    if let Ok(mut g) = PHYSICAL_KEY_CAPTURE.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(Box::new(handler));
    }
}

pub fn clear_physical_key_capture() {
    if let Ok(mut g) = PHYSICAL_KEY_CAPTURE.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
}

pub fn has_physical_key_capture() -> bool {
    PHYSICAL_KEY_CAPTURE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map(|g| g.is_some())
        .unwrap_or(false)
}

pub fn dispatch_physical_key_capture(code: &str) -> bool {
    let mut keep = false;
    let mut handled = false;
    if let Ok(mut g) = PHYSICAL_KEY_CAPTURE.get_or_init(|| Mutex::new(None)).lock() {
        if let Some(cb) = g.as_mut() {
            handled = true;
            keep = !cb(code);
        }
        if handled && !keep {
            *g = None;
        }
    }
    handled
}

// ── File Drag-and-Drop & Clipboard File/Image Paste Hooks ──

type FileDropCb = Box<dyn Fn(std::path::PathBuf) + 'static>;
type FileHoverCb = Box<dyn Fn(bool) + 'static>;
type ClipboardFileReader = fn() -> Option<std::path::PathBuf>;

thread_local! {
    static FILE_DROP_HANDLER: std::cell::RefCell<Option<FileDropCb>> = const { std::cell::RefCell::new(None) };
    static FILE_HOVER_HANDLER: std::cell::RefCell<Option<FileHoverCb>> = const { std::cell::RefCell::new(None) };
}

static CLIPBOARD_FILE_READER: OnceLock<Mutex<Option<ClipboardFileReader>>> = OnceLock::new();

pub fn set_file_drop_handler(cb: impl Fn(std::path::PathBuf) + 'static) {
    FILE_DROP_HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(cb)));
}

pub fn clear_file_drop_handler() {
    FILE_DROP_HANDLER.with(|h| *h.borrow_mut() = None);
}

pub fn set_file_hover_handler(cb: impl Fn(bool) + 'static) {
    FILE_HOVER_HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(cb)));
}

pub fn clear_file_hover_handler() {
    FILE_HOVER_HANDLER.with(|h| *h.borrow_mut() = None);
}

pub fn emit_dropped_file(path: std::path::PathBuf) -> bool {
    let mut handled = false;
    FILE_DROP_HANDLER.with(|h| {
        if let Some(cb) = h.borrow().as_ref() {
            cb(path);
            handled = true;
        }
    });
    handled
}

pub fn emit_file_hover(hovering: bool) -> bool {
    let mut handled = false;
    FILE_HOVER_HANDLER.with(|h| {
        if let Some(cb) = h.borrow().as_ref() {
            cb(hovering);
            handled = true;
        }
    });
    handled
}

pub fn set_clipboard_file_reader(reader: ClipboardFileReader) {
    if let Ok(mut g) = CLIPBOARD_FILE_READER.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(reader);
    }
}

pub fn try_read_clipboard_file() -> Option<std::path::PathBuf> {
    let reader = CLIPBOARD_FILE_READER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| *g)?;
    reader()
}
