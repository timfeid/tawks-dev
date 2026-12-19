//! Dynamic `libretro` C ABI frontend (`libloading`) for running real console cores
//! (SNES `snes9x`, NES `fceumm`, GBA `mgba`, Genesis `genesis_plus_gx`, PS1 `pcsx_rearmed`,
//! N64 `mupen64plus_next`, Arcade `fbneo`) natively inside Tawks/Forma with zero video streaming.

use crate::library::sha256_file;
use crate::{EmuCore, PadState};
use libloading::{Library, Symbol};
use std::collections::HashMap;
use std::ffi::{c_char, c_uint, c_void, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static NEXT_CORE_GEN: AtomicU64 = AtomicU64::new(1);
static ACTIVE_CORE_GEN: OnceLock<Mutex<HashMap<PathBuf, u64>>> = OnceLock::new();

fn active_core_map() -> &'static Mutex<HashMap<PathBuf, u64>> {
    ACTIVE_CORE_GEN.get_or_init(|| Mutex::new(HashMap::new()))
}

const RETRO_ENVIRONMENT_GET_CAN_DUPE: c_uint = 3;
const RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY: c_uint = 9;
const RETRO_ENVIRONMENT_SET_PIXEL_FORMAT: c_uint = 10;
const RETRO_ENVIRONMENT_GET_VARIABLE: c_uint = 15;
const RETRO_ENVIRONMENT_SET_VARIABLES: c_uint = 16;
const RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE: c_uint = 17;
const RETRO_ENVIRONMENT_GET_LIBRETRO_PATH: c_uint = 19;
const RETRO_ENVIRONMENT_GET_LOG_INTERFACE: c_uint = 27;
const RETRO_ENVIRONMENT_GET_CORE_ASSETS_DIRECTORY: c_uint = 30;
const RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY: c_uint = 31;
const RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO: c_uint = 32;
const RETRO_ENVIRONMENT_SET_GEOMETRY: c_uint = 37;
const RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION: c_uint = 52;
const RETRO_ENVIRONMENT_SET_CORE_OPTIONS: c_uint = 53;
const RETRO_ENVIRONMENT_SET_CORE_OPTIONS_INTL: c_uint = 54;
const RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2: c_uint = 67;
const RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2_INTL: c_uint = 68;

const RETRO_NUM_CORE_OPTION_VALUES_MAX: usize = 128;

#[repr(C)]
struct RetroCoreOptionValue {
    value: *const c_char,
    label: *const c_char,
}

#[repr(C)]
struct RetroCoreOptionDefinition {
    key: *const c_char,
    desc: *const c_char,
    info: *const c_char,
    values: [RetroCoreOptionValue; RETRO_NUM_CORE_OPTION_VALUES_MAX],
    default_value: *const c_char,
}

#[repr(C)]
struct RetroCoreOptionsIntl {
    us: *const RetroCoreOptionDefinition,
    local: *const RetroCoreOptionDefinition,
}

#[repr(C)]
struct RetroCoreOptionV2Definition {
    key: *const c_char,
    desc: *const c_char,
    desc_categorized: *const c_char,
    info: *const c_char,
    info_categorized: *const c_char,
    category_key: *const c_char,
    values: [RetroCoreOptionValue; RETRO_NUM_CORE_OPTION_VALUES_MAX],
    default_value: *const c_char,
}

#[repr(C)]
struct RetroCoreOptionsV2 {
    categories: *const c_void,
    definitions: *const RetroCoreOptionV2Definition,
}

#[repr(C)]
struct RetroCoreOptionsV2Intl {
    us: *const RetroCoreOptionsV2,
    local: *const RetroCoreOptionsV2,
}

#[repr(C)]
struct RetroLogCallback {
    log: unsafe extern "C" fn(c_uint, *const c_char),
}

unsafe extern "C" fn cb_log_noop(_level: c_uint, fmt: *const c_char) {
    if std::env::var_os("TAWKS_EMU_DEBUG").is_some() && !fmt.is_null() {
        if let Ok(s) = unsafe { std::ffi::CStr::from_ptr(fmt) }.to_str() {
            eprint!("[libretro-log] {s}");
        }
    }
}

#[repr(C)]
struct RetroVariable {
    key: *const c_char,
    value: *const c_char,
}

fn core_option_override(key: &str) -> Option<&'static [u8]> {
    match key {
        // Software CPU RDP/RSP so N64 (`mupen64plus_next`) renders directly into our CPU/GPU
        // framebuffer on macOS, Windows, and Linux without needing an external OpenGL HW context!
        // Use `dynamic_recompiler` + `Unfiltered` VI overlay for full-speed 60fps 3D gameplay
        // (skipping Angrylion's heavy CPU VI anti-aliasing pass cuts ~35% CPU & sharpens video).
        "mupen64plus-rdp-plugin" => Some(b"angrylion\0"),
        "mupen64plus-rsp-plugin" => Some(b"parallel\0"),
        // On Apple Silicon (aarch64), `mupen64plus_next` has no arm64 dynarec and falls back to
        // `cached_interpreter` anyway; select it explicitly so macOS arm64 never probes W^X JIT.
        "mupen64plus-cpucore" => {
            if cfg!(target_arch = "aarch64") {
                Some(b"cached_interpreter\0")
            } else {
                Some(b"dynamic_recompiler\0")
            }
        }
        "mupen64plus-angrylion-vioverlay" => Some(b"Unfiltered\0"),
        "mupen64plus-angrylion-sync" => Some(b"Low\0"),
        "mupen64plus-angrylion-multithread" => Some(b"all threads\0"),
        // N64 Expansion Pak (8MB RDRAM enabled) + Controller Paks (32KB Memory Paks on P1..P4)
        // so games like Army Men, DK64, Majora's Mask, Perfect Dark, Mario Kart save & boot cleanly!
        "mupen64plus-ForceDisableExtraMem" => Some(b"False\0"),
        "mupen64plus-pak1" => Some(b"memory\0"),
        "mupen64plus-pak2" => Some(b"memory\0"),
        "mupen64plus-pak3" => Some(b"memory\0"),
        "mupen64plus-pak4" => Some(b"memory\0"),
        // N64 analog stick sensitivity/deadzone & C-button mappings (mupen64plus_next leaves
        // astick_sensitivity at 0 in .bss if GET_VARIABLE fails, killing the control stick!).
        "mupen64plus-astick-deadzone" => Some(b"15\0"),
        "mupen64plus-astick-sensitivity" => Some(b"100\0"),
        "mupen64plus-r-cbutton" => Some(b"C1\0"),
        "mupen64plus-l-cbutton" => Some(b"C2\0"),
        "mupen64plus-d-cbutton" => Some(b"C3\0"),
        "mupen64plus-u-cbutton" => Some(b"C4\0"),
        "mupen64plus-alt-map" => Some(b"False\0"),
        _ => None,
    }
}

const RETRO_PIXEL_FORMAT_0RGB1555: c_uint = 0;
const RETRO_PIXEL_FORMAT_XRGB8888: c_uint = 1;
const RETRO_PIXEL_FORMAT_RGB565: c_uint = 2;

const RETRO_DEVICE_JOYPAD: c_uint = 1;
const RETRO_DEVICE_ANALOG: c_uint = 5;
const RETRO_DEVICE_INDEX_ANALOG_LEFT: c_uint = 0;
const RETRO_DEVICE_INDEX_ANALOG_RIGHT: c_uint = 1;
const RETRO_DEVICE_ID_ANALOG_X: c_uint = 0;
const RETRO_DEVICE_ID_ANALOG_Y: c_uint = 1;
const RETRO_MEMORY_SAVE_RAM: c_uint = 0;

#[repr(C)]
struct RetroGameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}

#[repr(C)]
#[derive(Default)]
struct RetroGameGeometry {
    base_width: c_uint,
    base_height: c_uint,
    max_width: c_uint,
    max_height: c_uint,
    aspect_ratio: f32,
}

#[repr(C)]
#[derive(Default)]
struct RetroSystemTiming {
    fps: f64,
    sample_rate: f64,
}

#[repr(C)]
#[derive(Default)]
struct RetroSystemAvInfo {
    geometry: RetroGameGeometry,
    timing: RetroSystemTiming,
}

struct CallbackState {
    pixel_format: c_uint,
    width: u32,
    height: u32,
    aspect_ratio: f32,
    fb_rgba: Vec<u8>,
    audio_pcm: Vec<i16>,
    pads: [PadState; 4],
    /// Smooth local analog stick axes per port: `[lx, ly, rx, ry]` in `-32767..=32767`.
    analog_axes: [[i16; 4]; 4],
    /// Whether physical D-pad (or keyboard direction) is held on each port so N64 doesn't
    /// mirror analog stick deflections onto N64 D-pad simultaneously.
    dpad_held: [bool; 4],
    is_n64: bool,
    /// Declared core option defaults registered via `SET_VARIABLES` / `SET_CORE_OPTIONS(_V2)`.
    core_defaults: HashMap<String, CString>,
    render_enabled: bool,
    sys_dir_c: CString,
    save_dir_c: CString,
    core_path_c: CString,
}

impl Default for CallbackState {
    fn default() -> Self {
        Self {
            pixel_format: RETRO_PIXEL_FORMAT_0RGB1555,
            width: 256,
            height: 224,
            aspect_ratio: 0.0,
            fb_rgba: vec![0u8; 256 * 224 * 4],
            audio_pcm: Vec::new(),
            pads: [PadState::default(); 4],
            analog_axes: [[0; 4]; 4],
            dpad_held: [false; 4],
            is_n64: false,
            core_defaults: HashMap::new(),
            render_enabled: true,
            sys_dir_c: CString::new(".").unwrap(),
            save_dir_c: CString::new(".").unwrap(),
            core_path_c: CString::new(".").unwrap(),
        }
    }
}

/// Feeds smooth physical controller analog sticks (`[lx, ly, rx, ry]` in `-32767..=32767`)
/// and D-pad state for up to 4 ports into the active libretro core.
pub fn set_local_analog_axes(axes: [[i16; 4]; 4], dpad_held: [bool; 4]) {
    with_cb_state(|st| {
        st.analog_axes = axes;
        st.dpad_held = dpad_held;
    });
}

static CB_STATE: OnceLock<Mutex<CallbackState>> = OnceLock::new();

fn with_cb_state<R>(f: impl FnOnce(&mut CallbackState) -> R) -> R {
    let mut g = CB_STATE
        .get_or_init(|| Mutex::new(CallbackState::default()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    f(&mut g)
}

unsafe extern "C" fn cb_environment(cmd: c_uint, data: *mut c_void) -> bool {
    if std::env::var_os("TAWKS_EMU_DEBUG").is_some() {
        eprintln!("[libretro-env] cmd={cmd} (raw=0x{cmd:x})");
    }
    with_cb_state(|st| match cmd {
            RETRO_ENVIRONMENT_GET_LOG_INTERFACE => {
                if !data.is_null() {
                    unsafe {
                        (*(data as *mut RetroLogCallback)).log = cb_log_noop;
                    }
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_PIXEL_FORMAT => {
                if !data.is_null() {
                    let fmt = unsafe { *(data as *const c_uint) };
                    if fmt <= RETRO_PIXEL_FORMAT_RGB565 {
                        st.pixel_format = fmt;
                        return true;
                    }
                }
                false
            }
            RETRO_ENVIRONMENT_GET_CAN_DUPE => {
                if !data.is_null() {
                    unsafe { *(data as *mut bool) = true };
                }
                true
            }
            RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY
            | RETRO_ENVIRONMENT_GET_CORE_ASSETS_DIRECTORY => {
                if !data.is_null() {
                    unsafe { *(data as *mut *const c_char) = st.sys_dir_c.as_ptr() };
                }
                true
            }
            RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY => {
                if !data.is_null() {
                    unsafe { *(data as *mut *const c_char) = st.save_dir_c.as_ptr() };
                }
                true
            }
            RETRO_ENVIRONMENT_GET_LIBRETRO_PATH => {
                if !data.is_null() {
                    unsafe { *(data as *mut *const c_char) = st.core_path_c.as_ptr() };
                }
                true
            }
            RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION => {
                if !data.is_null() {
                    unsafe { *(data as *mut c_uint) = 2 };
                }
                true
            }
            RETRO_ENVIRONMENT_SET_VARIABLES => {
                if !data.is_null() {
                    let mut ptr = data as *const RetroVariable;
                    unsafe {
                        while !(*ptr).key.is_null() {
                            if let (Ok(k), Ok(v)) = (
                                std::ffi::CStr::from_ptr((*ptr).key).to_str(),
                                if (*ptr).value.is_null() {
                                    Err(())
                                } else {
                                    std::ffi::CStr::from_ptr((*ptr).value).to_str().map_err(|_| ())
                                },
                            ) {
                                // Format: "Description; default|opt2|opt3"
                                if let Some((_, rest)) = v.split_once("; ") {
                                    let def = rest.split('|').next().unwrap_or(rest).trim();
                                    if let Ok(c) = CString::new(def) {
                                        st.core_defaults.insert(k.to_string(), c);
                                    }
                                }
                            }
                            ptr = ptr.add(1);
                        }
                    }
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_CORE_OPTIONS | RETRO_ENVIRONMENT_SET_CORE_OPTIONS_INTL => {
                if !data.is_null() {
                    let defs = if cmd == RETRO_ENVIRONMENT_SET_CORE_OPTIONS_INTL {
                        unsafe { (*(data as *const RetroCoreOptionsIntl)).us }
                    } else {
                        data as *const RetroCoreOptionDefinition
                    };
                    if !defs.is_null() {
                        let mut ptr = defs;
                        unsafe {
                            while !(*ptr).key.is_null() {
                                if let Ok(k) = std::ffi::CStr::from_ptr((*ptr).key).to_str() {
                                    let val_ptr = if !(*ptr).default_value.is_null() {
                                        (*ptr).default_value
                                    } else {
                                        (*ptr).values[0].value
                                    };
                                    if !val_ptr.is_null() {
                                        if let Ok(def) = std::ffi::CStr::from_ptr(val_ptr).to_str() {
                                            if let Ok(c) = CString::new(def) {
                                                st.core_defaults.insert(k.to_string(), c);
                                            }
                                        }
                                    }
                                }
                                ptr = ptr.add(1);
                            }
                        }
                        return true;
                    }
                }
                false
            }
            RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2 | RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2_INTL => {
                if !data.is_null() {
                    let opts = if cmd == RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2_INTL {
                        unsafe { (*(data as *const RetroCoreOptionsV2Intl)).us }
                    } else {
                        data as *const RetroCoreOptionsV2
                    };
                    if !opts.is_null() {
                        let defs = unsafe { (*opts).definitions };
                        if !defs.is_null() {
                            let mut ptr = defs;
                            unsafe {
                                while !(*ptr).key.is_null() {
                                    if let Ok(k) = std::ffi::CStr::from_ptr((*ptr).key).to_str() {
                                        let val_ptr = if !(*ptr).default_value.is_null() {
                                            (*ptr).default_value
                                        } else {
                                            (*ptr).values[0].value
                                        };
                                        if !val_ptr.is_null() {
                                            if let Ok(def) =
                                                std::ffi::CStr::from_ptr(val_ptr).to_str()
                                            {
                                                if let Ok(c) = CString::new(def) {
                                                    st.core_defaults.insert(k.to_string(), c);
                                                }
                                            }
                                        }
                                    }
                                    ptr = ptr.add(1);
                                }
                            }
                            return true;
                        }
                    }
                }
                false
            }
            RETRO_ENVIRONMENT_GET_VARIABLE => {
                if !data.is_null() {
                    let var = unsafe { &mut *(data as *mut RetroVariable) };
                    if !var.key.is_null() {
                        if let Ok(k) = unsafe { std::ffi::CStr::from_ptr(var.key) }.to_str() {
                            if let Some(val) = core_option_override(k) {
                                if std::env::var_os("TAWKS_EMU_DEBUG").is_some() {
                                    eprintln!("[libretro-var] {k} => {:?}", std::ffi::CStr::from_bytes_with_nul(val));
                                }
                                var.value = val.as_ptr() as *const c_char;
                                return true;
                            } else if let Some(def) = st.core_defaults.get(k) {
                                var.value = def.as_ptr();
                                return true;
                            } else if std::env::var_os("TAWKS_EMU_DEBUG").is_some() {
                                eprintln!("[libretro-var] UNSET {k}");
                            }
                        }
                    }
                    var.value = std::ptr::null();
                }
                false
            }
            RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE => {
                if !data.is_null() {
                    unsafe { *(data as *mut bool) = false };
                }
                true
            }
            RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO => {
                if !data.is_null() {
                    let av = unsafe { &*(data as *const RetroSystemAvInfo) };
                    if av.geometry.aspect_ratio.is_finite() && av.geometry.aspect_ratio > 0.1 {
                        st.aspect_ratio = av.geometry.aspect_ratio;
                    } else if av.geometry.base_width > 0 && av.geometry.base_height > 0 {
                        st.aspect_ratio =
                            av.geometry.base_width as f32 / av.geometry.base_height as f32;
                    }
                    return true;
                }
                false
            }
            RETRO_ENVIRONMENT_SET_GEOMETRY => {
                if !data.is_null() {
                    let geom = unsafe { &*(data as *const RetroGameGeometry) };
                    if geom.aspect_ratio.is_finite() && geom.aspect_ratio > 0.1 {
                        st.aspect_ratio = geom.aspect_ratio;
                    } else if geom.base_width > 0 && geom.base_height > 0 {
                        st.aspect_ratio = geom.base_width as f32 / geom.base_height as f32;
                    }
                    return true;
                }
                false
            }
            _ => false,
    })
}

unsafe extern "C" fn cb_video_refresh(
    data: *const c_void,
    width: c_uint,
    height: c_uint,
    pitch: usize,
) {
    if std::env::var_os("TAWKS_EMU_DEBUG").is_some() {
        static LOG_N: AtomicU64 = AtomicU64::new(0);
        if LOG_N.fetch_add(1, Ordering::Relaxed) < 8 {
            eprintln!("[libretro-vid] data={data:?} {width}x{height} pitch={pitch}");
        }
    }
    if data.is_null() || (data as usize) == usize::MAX || width == 0 || height == 0 {
        return;
    }
    with_cb_state(|st| {
        if !st.render_enabled {
            return;
        }
        let w = width as usize;
        let h = height as usize;
        st.width = width;
        st.height = height;
        let needed = w * h * 4;
        if st.fb_rgba.len() != needed {
            st.fb_rgba.resize(needed, 255);
        }
        let src = data as *const u8;
        match st.pixel_format {
            RETRO_PIXEL_FORMAT_XRGB8888 => {
                for y in 0..h {
                    let row = unsafe { std::slice::from_raw_parts(src.add(y * pitch), w * 4) };
                    let dst = &mut st.fb_rgba[y * w * 4..(y + 1) * w * 4];
                    for x in 0..w {
                        // Little-endian XRGB8888 -> [B, G, R, X] -> RGBA
                        dst[x * 4] = row[x * 4 + 2];
                        dst[x * 4 + 1] = row[x * 4 + 1];
                        dst[x * 4 + 2] = row[x * 4];
                        dst[x * 4 + 3] = 255;
                    }
                }
            }
            RETRO_PIXEL_FORMAT_RGB565 => {
                for y in 0..h {
                    let row = unsafe { std::slice::from_raw_parts(src.add(y * pitch), w * 2) };
                    let dst = &mut st.fb_rgba[y * w * 4..(y + 1) * w * 4];
                    for x in 0..w {
                        let px = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                        let r = (((px >> 11) & 0x1F) * 255 / 31) as u8;
                        let g = (((px >> 5) & 0x3F) * 255 / 63) as u8;
                        let b = ((px & 0x1F) * 255 / 31) as u8;
                        dst[x * 4] = r;
                        dst[x * 4 + 1] = g;
                        dst[x * 4 + 2] = b;
                        dst[x * 4 + 3] = 255;
                    }
                }
            }
            _ => {
                // 0RGB1555
                for y in 0..h {
                    let row = unsafe { std::slice::from_raw_parts(src.add(y * pitch), w * 2) };
                    let dst = &mut st.fb_rgba[y * w * 4..(y + 1) * w * 4];
                    for x in 0..w {
                        let px = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]);
                        let r = (((px >> 10) & 0x1F) * 255 / 31) as u8;
                        let g = (((px >> 5) & 0x1F) * 255 / 31) as u8;
                        let b = ((px & 0x1F) * 255 / 31) as u8;
                        dst[x * 4] = r;
                        dst[x * 4 + 1] = g;
                        dst[x * 4 + 2] = b;
                        dst[x * 4 + 3] = 255;
                    }
                }
            }
        }
    });
}

unsafe extern "C" fn cb_audio_sample(left: i16, right: i16) {
    with_cb_state(|st| {
        if st.render_enabled {
            st.audio_pcm.push(left);
            st.audio_pcm.push(right);
        }
    });
}

unsafe extern "C" fn cb_audio_sample_batch(data: *const i16, frames: usize) -> usize {
    if data.is_null() || frames == 0 {
        return 0;
    }
    with_cb_state(|st| {
        if st.render_enabled {
            let slice = unsafe { std::slice::from_raw_parts(data, frames * 2) };
            st.audio_pcm.extend_from_slice(slice);
        }
    });
    frames
}

unsafe extern "C" fn cb_input_poll() {}

unsafe extern "C" fn cb_input_state(
    port: c_uint,
    device: c_uint,
    index: c_uint,
    id: c_uint,
) -> i16 {
    if port >= 4 {
        return 0;
    }
    if device == RETRO_DEVICE_JOYPAD && id < 16 {
        return with_cb_state(|st| {
            let p_idx = port as usize;
            // On N64, when the player is steering with the physical analog stick and NOT pressing
            // the D-pad, suppress digital D-pad bits (4..=7) so analog stick movement doesn't also
            // fire N64 D-pad bindings (taunts, camera/menu double-step, etc.).
            if st.is_n64 && (4..=7).contains(&id) {
                let ax = st.analog_axes[p_idx];
                if (ax[0] != 0 || ax[1] != 0) && !st.dpad_held[p_idx] {
                    return 0;
                }
            }
            if (st.pads[p_idx].0 & (1u16 << id)) != 0 {
                1
            } else {
                0
            }
        });
    }
    // Analog sticks: prefer smooth physical controller axes (`lx, ly, rx, ry`) when active,
    // falling back to digital D-pad / WASD / Arrow keys on the Left Stick so keyboard & netplay
    // steer N64 & PS1 analog games out of the box!
    if device == RETRO_DEVICE_ANALOG {
        return with_cb_state(|st| {
            let p_idx = port as usize;
            let ax = st.analog_axes[p_idx];
            match index {
                RETRO_DEVICE_INDEX_ANALOG_LEFT => {
                    if ax[0] != 0 || ax[1] != 0 {
                        return match id {
                            RETRO_DEVICE_ID_ANALOG_X => ax[0],
                            RETRO_DEVICE_ID_ANALOG_Y => ax[1],
                            _ => 0,
                        };
                    }
                    let p = st.pads[p_idx];
                    match id {
                        RETRO_DEVICE_ID_ANALOG_X => {
                            let l = (p.0 & PadState::LEFT) != 0;
                            let r = (p.0 & PadState::RIGHT) != 0;
                            match (l, r) {
                                (true, false) => -32767,
                                (false, true) => 32767,
                                _ => 0,
                            }
                        }
                        RETRO_DEVICE_ID_ANALOG_Y => {
                            let u = (p.0 & PadState::UP) != 0;
                            let d = (p.0 & PadState::DOWN) != 0;
                            match (u, d) {
                                (true, false) => -32767,
                                (false, true) => 32767,
                                _ => 0,
                            }
                        }
                        _ => 0,
                    }
                }
                RETRO_DEVICE_INDEX_ANALOG_RIGHT => match id {
                    RETRO_DEVICE_ID_ANALOG_X => ax[2],
                    RETRO_DEVICE_ID_ANALOG_Y => ax[3],
                    _ => 0,
                },
                _ => 0,
            }
        });
    }
    0
}

/// Live loaded `libretro` core running a local ROM natively in-process.
pub struct LibretroCore {
    lib: Library,
    core_key: PathBuf,
    instance_gen: u64,
    core_id: String,
    core_sha256: String,
    rom_title: String,
    rom_sha256: String,
    _rom_bytes: Vec<u8>,
    _rom_path_c: CString,
    width: u32,
    height: u32,
    aspect_ratio: f32,
    fps: f64,
    sample_rate: u32,
    fb_copy: Vec<u8>,
    ram_copy: Vec<u8>,
}

// Safety: `LibretroCore` is driven exclusively from a single emulation thread at a time.
unsafe impl Send for LibretroCore {}

/// Extracts the inner ROM file from a `.zip` archive for non-arcade libretro cores
/// (e.g. `snes9x`, `mgba`, `gambatte`, `mupen64plus_next`, `fceumm`, `genesis_plus_gx`),
/// caching it under `<parent>/.unpacked/` so `info.path` carries the true ROM extension.
fn load_or_unpack_rom(rom_path: &Path, core_id: &str) -> Result<(PathBuf, Vec<u8>), String> {
    let ext = rom_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let lower_core = core_id.to_ascii_lowercase();
    let is_arcade_core =
        lower_core.contains("fbneo") || lower_core.contains("mame") || lower_core.contains("fba");

    if ext == "7z" && !is_arcade_core {
        // Unpack `.7z` archives (e.g. PS1 `.cue`/`.bin` disc images) via system bsdtar (`tar -xf`,
        // built into both macOS and Windows 10/11) or `7z`, caching under `<parent>/.unpacked/<stem>/`.
        let stem = rom_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("rom");
        let unpack_dir = rom_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(".unpacked")
            .join(stem);
        let _ = std::fs::create_dir_all(&unpack_dir);
        let pick_extracted = |dir: &Path| -> Option<PathBuf> {
            let mut best: Option<(u8, u64, PathBuf)> = None;
            let mut stack = vec![dir.to_path_buf()];
            while let Some(d) = stack.pop() {
                if let Ok(rd) = std::fs::read_dir(&d) {
                    for ent in rd.flatten() {
                        let p = ent.path();
                        if p.is_dir() {
                            stack.push(p);
                            continue;
                        }
                        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                        if fname.starts_with("._") {
                            continue;
                        }
                        let e = p
                            .extension()
                            .and_then(|s| s.to_str())
                            .map(|s| s.to_ascii_lowercase())
                            .unwrap_or_default();
                        let prio = match e.as_str() {
                            "cue" | "chd" | "m3u" | "pbp" => 3,
                            "sfc" | "smc" | "nes" | "gb" | "gbc" | "gba" | "md" | "z64" | "n64" | "v64" => 2,
                            "bin" | "iso" | "img" => 1,
                            _ => 0,
                        };
                        if prio == 0 {
                            continue;
                        }
                        let sz = ent.metadata().map(|m| m.len()).unwrap_or(0);
                        if best.as_ref().map_or(true, |b| (prio, sz) > (b.0, b.1)) {
                            best = Some((prio, sz, p));
                        }
                    }
                }
            }
            best.map(|b| b.2)
        };
        if pick_extracted(&unpack_dir).is_none() {
            let ok = std::process::Command::new("tar")
                .args(["-xf"])
                .arg(rom_path)
                .arg("-C")
                .arg(&unpack_dir)
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                let _ = std::process::Command::new("7z")
                    .args(["x", "-y"])
                    .arg(format!("-o{}", unpack_dir.display()))
                    .arg(rom_path)
                    .status();
            }
        }
        let target = pick_extracted(&unpack_dir)
            .ok_or_else(|| format!("failed to unpack .7z archive {}", rom_path.display()))?;
        let sz = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        // Large disc images (PS1 .cue/.bin) are read directly from `info.path` by the core
        let bytes = if sz <= 64 * 1024 * 1024 {
            std::fs::read(&target).map_err(|e| format!("read unpacked rom: {e}"))?
        } else {
            Vec::new()
        };
        return Ok((target, bytes));
    }

    if ext != "zip" || is_arcade_core {
        let bytes = std::fs::read(rom_path).map_err(|e| format!("read rom: {e}"))?;
        return Ok((rom_path.to_path_buf(), bytes));
    }

    let file = std::fs::File::open(rom_path).map_err(|e| format!("open zip rom: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("invalid zip rom {}: {e}", rom_path.display()))?;

    const ROM_EXTS: &[&str] = &[
        "sfc", "smc", "nes", "fds", "gb", "gbc", "gba", "md", "gen", "smd", "z64", "n64", "v64",
        "bin", "cue", "iso", "chd", "pbp", "gcm", "rvz",
    ];
    let mut chosen_idx: Option<usize> = None;
    let mut best_fallback: Option<(usize, u64)> = None;
    for i in 0..archive.len() {
        let Ok(entry) = archive.by_index(i) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let name = entry.name();
        let entry_ext = Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if ROM_EXTS.contains(&entry_ext.as_str()) {
            chosen_idx = Some(i);
            break;
        }
        let sz = entry.size();
        if best_fallback.map_or(true, |(_, best)| sz > best) {
            best_fallback = Some((i, sz));
        }
    }
    let idx = chosen_idx
        .or_else(|| best_fallback.map(|(i, _)| i))
        .ok_or_else(|| format!("zip archive {} contains no ROM files", rom_path.display()))?;

    let mut entry = archive
        .by_index(idx)
        .map_err(|e| format!("read zip entry: {e}"))?;
    let inner_name = Path::new(entry.name())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("rom.bin")
        .to_string();
    let mut bytes = Vec::with_capacity(entry.size().min(128 * 1024 * 1024) as usize);
    std::io::Read::read_to_end(&mut entry, &mut bytes)
        .map_err(|e| format!("unpack zip rom: {e}"))?;

    let unpacked_dir = rom_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(".unpacked");
    let _ = std::fs::create_dir_all(&unpacked_dir);
    let unpacked_path = unpacked_dir.join(&inner_name);
    if !unpacked_path.exists()
        || std::fs::metadata(&unpacked_path).map(|m| m.len()).ok() != Some(bytes.len() as u64)
    {
        let _ = std::fs::write(&unpacked_path, &bytes);
    }
    Ok((unpacked_path, bytes))
}

#[cfg(target_os = "macos")]
fn load_core_library(core_path: &Path) -> Result<Library, String> {
    if let Ok(lib) = unsafe { Library::new(core_path) } {
        return Ok(lib);
    }
    // Downloaded .dylibs on Apple Silicon may carry quarantine or lack an ad-hoc signature.
    let _ = std::process::Command::new("xattr")
        .args(["-d", "com.apple.quarantine"])
        .arg(core_path)
        .status();
    let _ = std::process::Command::new("codesign")
        .args(["--force", "--sign", "-"])
        .arg(core_path)
        .status();
    unsafe { Library::new(core_path) }
        .map_err(|e| format!("failed to load libretro core {}: {e}", core_path.display()))
}

#[cfg(not(target_os = "macos"))]
fn load_core_library(core_path: &Path) -> Result<Library, String> {
    unsafe { Library::new(core_path) }
        .map_err(|e| format!("failed to load libretro core {}: {e}", core_path.display()))
}

impl LibretroCore {
    /// Loads a compiled `libretro` core shared library (`.dylib`/`.so`/`.dll`) and boots `rom_path`.
    pub fn load(
        core_path: impl AsRef<Path>,
        rom_path: impl AsRef<Path>,
        save_dir: impl AsRef<Path>,
    ) -> Result<Self, String> {
        let core_path = core_path.as_ref();
        let rom_path = rom_path.as_ref();
        let core_sha256 = sha256_file(core_path)?;
        let rom_sha256 = sha256_file(rom_path)?;
        let core_id = core_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("libretro")
            .to_string();
        let (effective_rom_path, rom_bytes) = load_or_unpack_rom(rom_path, &core_id)?;
        let rom_title = rom_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("ROM")
            .to_string();

        let sys_dir = core_path.parent().unwrap_or_else(|| Path::new("."));
        let save_dir_p: PathBuf = save_dir.as_ref().to_path_buf();
        let _ = std::fs::create_dir_all(&save_dir_p);

        with_cb_state(|st| {
            st.sys_dir_c = CString::new(sys_dir.to_string_lossy().as_bytes())
                .unwrap_or_else(|_| CString::new(".").unwrap());
            st.save_dir_c = CString::new(save_dir_p.to_string_lossy().as_bytes())
                .unwrap_or_else(|_| CString::new(".").unwrap());
            st.core_path_c = CString::new(core_path.to_string_lossy().as_bytes())
                .unwrap_or_else(|_| CString::new(".").unwrap());
            st.audio_pcm.clear();
            st.fb_rgba.clear();
            st.width = 0;
            st.height = 0;
            st.aspect_ratio = 0.0;
            st.is_n64 = core_id.to_ascii_lowercase().contains("mupen64");
            st.core_defaults.clear();
            st.analog_axes = [[0; 4]; 4];
            st.dpad_held = [false; 4];
        });

        let lib = load_core_library(core_path)?;
        let core_key = core_path
            .canonicalize()
            .unwrap_or_else(|_| core_path.to_path_buf());
        let instance_gen = NEXT_CORE_GEN.fetch_add(1, Ordering::SeqCst);

        let rom_path_c = CString::new(effective_rom_path.to_string_lossy().as_bytes())
            .map_err(|_| "invalid ROM path (null byte)".to_string())?;

        // Serialize singleton libretro C globals across core load/unload boundaries.
        let mut gen_map = active_core_map()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let had_active = gen_map.contains_key(&core_key);

        unsafe {
            let set_env: Symbol<unsafe extern "C" fn(unsafe extern "C" fn(c_uint, *mut c_void) -> bool)> =
                lib.get(b"retro_set_environment\0").map_err(|e| e.to_string())?;
            let set_vid: Symbol<unsafe extern "C" fn(unsafe extern "C" fn(*const c_void, c_uint, c_uint, usize))> =
                lib.get(b"retro_set_video_refresh\0").map_err(|e| e.to_string())?;
            let set_aud: Symbol<unsafe extern "C" fn(unsafe extern "C" fn(i16, i16))> =
                lib.get(b"retro_set_audio_sample\0").map_err(|e| e.to_string())?;
            let set_aud_batch: Symbol<unsafe extern "C" fn(unsafe extern "C" fn(*const i16, usize) -> usize)> =
                lib.get(b"retro_set_audio_sample_batch\0").map_err(|e| e.to_string())?;
            let set_poll: Symbol<unsafe extern "C" fn(unsafe extern "C" fn())> =
                lib.get(b"retro_set_input_poll\0").map_err(|e| e.to_string())?;
            let set_state: Symbol<unsafe extern "C" fn(unsafe extern "C" fn(c_uint, c_uint, c_uint, c_uint) -> i16)> =
                lib.get(b"retro_set_input_state\0").map_err(|e| e.to_string())?;
            let retro_init: Symbol<unsafe extern "C" fn()> =
                lib.get(b"retro_init\0").map_err(|e| e.to_string())?;
            let retro_load_game: Symbol<unsafe extern "C" fn(*const RetroGameInfo) -> bool> =
                lib.get(b"retro_load_game\0").map_err(|e| e.to_string())?;
            let retro_get_av: Symbol<unsafe extern "C" fn(*mut RetroSystemAvInfo)> =
                lib.get(b"retro_get_system_av_info\0").map_err(|e| e.to_string())?;

            // If a previous instance of this same dylib is still alive (e.g. caller replaced
            // session after calling `load()`), cleanly tear down the old singleton BEFORE
            // re-initializing so its `Drop` won't later null out our new `GFX.Screen`!
            if had_active {
                if let Ok(unload) = lib.get::<unsafe extern "C" fn()>(b"retro_unload_game\0") {
                    unload();
                }
                if let Ok(deinit) = lib.get::<unsafe extern "C" fn()>(b"retro_deinit\0") {
                    deinit();
                }
            }

            set_env(cb_environment);
            set_vid(cb_video_refresh);
            set_aud(cb_audio_sample);
            set_aud_batch(cb_audio_sample_batch);
            set_poll(cb_input_poll);
            set_state(cb_input_state);
            retro_init();

            let info = RetroGameInfo {
                path: rom_path_c.as_ptr(),
                data: if rom_bytes.is_empty() {
                    std::ptr::null()
                } else {
                    rom_bytes.as_ptr() as *const c_void
                },
                size: rom_bytes.len(),
                meta: std::ptr::null(),
            };
            if !retro_load_game(&info) {
                if let Ok(deinit) = lib.get::<unsafe extern "C" fn()>(b"retro_deinit\0") {
                    deinit();
                }
                gen_map.remove(&core_key);
                return Err(format!("libretro core rejected ROM {}", rom_path.display()));
            }
            gen_map.insert(core_key.clone(), instance_gen);
            drop(gen_map);

            let mut av = RetroSystemAvInfo::default();
            retro_get_av(&mut av);
            let w = av.geometry.base_width.max(160);
            let h = av.geometry.base_height.max(120);
            let aspect_ratio = if av.geometry.aspect_ratio.is_finite() && av.geometry.aspect_ratio > 0.1 {
                av.geometry.aspect_ratio
            } else {
                let raw = w as f32 / h as f32;
                // Non-square console framebuffers (e.g. N64 Angrylion 640x240, SNES/PS1 hi-res 512x224)
                if raw > 2.0 && h <= 288 {
                    4.0 / 3.0
                } else {
                    raw
                }
            };
            with_cb_state(|st| {
                st.aspect_ratio = aspect_ratio;
            });
            let fps = if av.timing.fps > 10.0 { av.timing.fps } else { 60.0 };
            let sample_rate = if av.timing.sample_rate > 8_000.0 {
                av.timing.sample_rate.round() as u32
            } else {
                48_000
            };

            Ok(Self {
                lib,
                core_key,
                instance_gen,
                core_id,
                core_sha256,
                rom_title,
                rom_sha256,
                _rom_bytes: rom_bytes,
                _rom_path_c: rom_path_c,
                width: w,
                height: h,
                aspect_ratio,
                fps,
                sample_rate,
                fb_copy: vec![0u8; (w * h * 4) as usize],
                ram_copy: Vec::new(),
            })
        }
    }
}

impl Drop for LibretroCore {
    fn drop(&mut self) {
        let mut gen_map = active_core_map()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // Only tear down the singleton C library if this instance still owns it; prevents a stale
        // `LibretroCore` drop from calling `retro_deinit()` out from under a newly loaded ROM!
        if gen_map.get(&self.core_key).copied() != Some(self.instance_gen) {
            return;
        }
        gen_map.remove(&self.core_key);
        unsafe {
            if let Ok(unload) = self.lib.get::<unsafe extern "C" fn()>(b"retro_unload_game\0") {
                unload();
            }
            if let Ok(deinit) = self.lib.get::<unsafe extern "C" fn()>(b"retro_deinit\0") {
                deinit();
            }
        }
    }
}

impl EmuCore for LibretroCore {
    fn core_id(&self) -> &str {
        &self.core_id
    }
    fn rom_title(&self) -> &str {
        &self.rom_title
    }
    fn rom_sha256(&self) -> &str {
        &self.rom_sha256
    }
    fn core_sha256(&self) -> &str {
        &self.core_sha256
    }
    fn width(&self) -> u32 {
        self.width
    }
    fn height(&self) -> u32 {
        self.height
    }
    fn aspect_ratio(&self) -> f32 {
        if self.aspect_ratio.is_finite() && self.aspect_ratio > 0.1 {
            // Guard against cores reporting non-square 640x240 as 2.67 aspect ratio
            if self.aspect_ratio > 2.0 && self.height <= 288 {
                return 4.0 / 3.0;
            }
            self.aspect_ratio
        } else {
            let raw = self.width.max(1) as f32 / self.height.max(1) as f32;
            if raw > 2.0 && self.height <= 288 {
                4.0 / 3.0
            } else {
                raw
            }
        }
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn fps(&self) -> f64 {
        self.fps
    }

    fn step(&mut self, pads: &[PadState; 4], render: bool) {
        with_cb_state(|st| {
            st.pads = *pads;
            st.render_enabled = render;
        });
        unsafe {
            if let Ok(run) = self.lib.get::<unsafe extern "C" fn()>(b"retro_run\0") {
                run();
            }
        }
        if render {
            with_cb_state(|st| {
                if st.width > 0
                    && st.height > 0
                    && st.fb_rgba.len() == (st.width as usize * st.height as usize * 4)
                {
                    self.width = st.width;
                    self.height = st.height;
                    if st.aspect_ratio.is_finite() && st.aspect_ratio > 0.1 {
                        self.aspect_ratio = st.aspect_ratio;
                    }
                    if self.fb_copy.len() != st.fb_rgba.len() {
                        self.fb_copy.resize(st.fb_rgba.len(), 255);
                    }
                    self.fb_copy.copy_from_slice(&st.fb_rgba);
                }
            });
            // Refresh system RAM snapshot for Retro Trophy RAM watches (capped at 512 KB)
            unsafe {
                if let (Ok(sz_fn), Ok(ptr_fn)) = (
                    self.lib.get::<unsafe extern "C" fn(c_uint) -> usize>(b"retro_get_memory_size\0"),
                    self.lib.get::<unsafe extern "C" fn(c_uint) -> *mut c_void>(b"retro_get_memory_data\0"),
                ) {
                    const RETRO_MEMORY_SYSTEM_RAM: c_uint = 2;
                    let sz = sz_fn(RETRO_MEMORY_SYSTEM_RAM).min(512 * 1024);
                    let ptr = ptr_fn(RETRO_MEMORY_SYSTEM_RAM) as *const u8;
                    if sz > 0 && !ptr.is_null() {
                        if self.ram_copy.len() != sz {
                            self.ram_copy.resize(sz, 0);
                        }
                        std::ptr::copy_nonoverlapping(ptr, self.ram_copy.as_mut_ptr(), sz);
                    }
                }
            }
        }
    }

    fn framebuffer_rgba(&self) -> &[u8] {
        &self.fb_copy
    }

    fn take_audio_pcm(&mut self) -> Vec<i16> {
        with_cb_state(|st| std::mem::take(&mut st.audio_pcm))
    }

    fn serialize(&self) -> Vec<u8> {
        unsafe {
            let Ok(sz_fn) = self.lib.get::<unsafe extern "C" fn() -> usize>(b"retro_serialize_size\0") else {
                return Vec::new();
            };
            let Ok(ser_fn) =
                self.lib.get::<unsafe extern "C" fn(*mut c_void, usize) -> bool>(b"retro_serialize\0")
            else {
                return Vec::new();
            };
            let sz = sz_fn();
            if sz == 0 {
                return Vec::new();
            }
            let mut buf = vec![0u8; sz];
            if ser_fn(buf.as_mut_ptr() as *mut c_void, sz) {
                buf
            } else {
                Vec::new()
            }
        }
    }

    fn unserialize(&mut self, data: &[u8]) -> bool {
        if data.is_empty() {
            return false;
        }
        unsafe {
            let Ok(unser_fn) = self
                .lib
                .get::<unsafe extern "C" fn(*const c_void, usize) -> bool>(b"retro_unserialize\0")
            else {
                return false;
            };
            unser_fn(data.as_ptr() as *const c_void, data.len())
        }
    }

    fn sram_save(&self) -> Vec<u8> {
        unsafe {
            let Ok(sz_fn) = self
                .lib
                .get::<unsafe extern "C" fn(c_uint) -> usize>(b"retro_get_memory_size\0")
            else {
                return Vec::new();
            };
            let Ok(ptr_fn) = self
                .lib
                .get::<unsafe extern "C" fn(c_uint) -> *mut c_void>(b"retro_get_memory_data\0")
            else {
                return Vec::new();
            };
            let sz = sz_fn(RETRO_MEMORY_SAVE_RAM);
            let ptr = ptr_fn(RETRO_MEMORY_SAVE_RAM) as *const u8;
            if sz == 0 || ptr.is_null() {
                return Vec::new();
            }
            std::slice::from_raw_parts(ptr, sz).to_vec()
        }
    }

    fn sram_load(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        unsafe {
            let Ok(sz_fn) = self
                .lib
                .get::<unsafe extern "C" fn(c_uint) -> usize>(b"retro_get_memory_size\0")
            else {
                return;
            };
            let Ok(ptr_fn) = self
                .lib
                .get::<unsafe extern "C" fn(c_uint) -> *mut c_void>(b"retro_get_memory_data\0")
            else {
                return;
            };
            let sz = sz_fn(RETRO_MEMORY_SAVE_RAM);
            let ptr = ptr_fn(RETRO_MEMORY_SAVE_RAM) as *mut u8;
            if sz > 0 && !ptr.is_null() {
                let n = sz.min(data.len());
                std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, n);
            }
        }
    }

    fn read_system_ram(&self) -> &[u8] {
        &self.ram_copy
    }

    fn reset(&mut self) {
        unsafe {
            if let Ok(reset_fn) = self.lib.get::<unsafe extern "C" fn()>(b"retro_reset\0") {
                reset_fn();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n64_mario_party_clears_stale_fb_and_renders_frames() {
        let lib = crate::library::EmuLibrary::default();
        let Some(core_path) = lib.find_installed_core("mupen64plus_next") else {
            return;
        };
        let rom_candidates = [
            "Mario Party 2 (U) [!].z64",
            "Mario Party 3 (USA).zip",
            "Mario Party (Japan).zip",
        ];
        let Some(rom_path) = rom_candidates
            .iter()
            .map(|name| lib.roms_dir.join(name))
            .find(|p| p.exists())
        else {
            return;
        };
        // Seed CB_STATE with stale non-black pixels from a hypothetical prior core.
        with_cb_state(|st| {
            st.width = 256;
            st.height = 224;
            st.fb_rgba = vec![200u8; 256 * 224 * 4];
        });
        let mut core = LibretroCore::load(&core_path, &rom_path, &lib.saves_dir)
            .expect("load mupen64plus_next + Mario Party");
        // Frame 0 must NOT leak stale pixels from the previous core.
        core.step(&[PadState::default(); 4], true);
        let frame0_px = core
            .framebuffer_rgba()
            .chunks_exact(4)
            .filter(|px| px[0] > 4 || px[1] > 4 || px[2] > 4)
            .count();
        assert_eq!(frame0_px, 0, "stale framebuffer must be cleared on core load");

        let mut max_px = 0usize;
        for _ in 0..240 {
            core.step(&[PadState::default(); 4], true);
            let px = core
                .framebuffer_rgba()
                .chunks_exact(4)
                .filter(|px| px[0] > 4 || px[1] > 4 || px[2] > 4)
                .count();
            max_px = max_px.max(px);
        }
        assert!(
            max_px > 1_000,
            "Mario Party N64 must produce visible frames (got max_px={max_px})"
        );
    }
}
