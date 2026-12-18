//! Userspace macOS `IOHIDManager` driver for USB HID rhythm game instruments
//! (Harmonix PS3/Wii Rock Band Drum Kits & Guitars `12ba:*` / `1bad:*`, RedOctane `1430:*`).
//!
//! `gilrs`'s built-in SDL mapping DB omits many PS3/USB rhythm instruments, and WKWebView's
//! sandboxed iframe hides unmapped HID joysticks from `navigator.getGamepads()`.
//! Reading them directly via macOS `IOHIDManager` (shared access, zero kext, zero reboot)
//! maps PS3 Square/Cross/Circle/Triangle/L1/Select/Hat directly to Web Gamepad standard
//! buttons so Rock Band drums and guitars work out of the box in Encore.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};

/// Snapshot of one connected USB HID rhythm instrument in Web Gamepad standard layout.
#[derive(Clone, Debug, PartialEq)]
pub struct HidInstrumentPad {
    pub id: String,
    pub axes: [f32; 4],
    pub buttons: [f32; 17],
}

/// Supported vendor IDs for USB HID rhythm controllers (Sony/Harmonix, Harmonix, RedOctane).
pub const INSTRUMENT_VIDS: [u16; 3] = [0x12ba, 0x1bad, 0x1430];

/// Map a 1-based HID Button usage (`page == 0x09`) on PS3/Harmonix instruments to
/// Web Gamepad API standard button index (`0..17`).
pub fn ps3_button_to_web_index(usage: u32) -> Option<usize> {
    match usage {
        1 => Some(2),  // Square   -> West  (Blue drum pad / Blue fret)
        2 => Some(0),  // Cross    -> South (Green drum pad / Green fret)
        3 => Some(1),  // Circle   -> East  (Red drum pad / Red fret)
        4 => Some(3),  // Triangle -> North (Yellow drum pad / Yellow fret)
        5 => Some(4),  // L1       -> LB    (Kick pedal / Orange fret)
        6 => Some(5),  // R1       -> RB    (2nd kick pedal)
        7 => Some(6),  // L2       -> LT
        8 => Some(7),  // R2       -> RT
        9 => Some(8),  // Select   -> Back  (Star Power / Overdrive)
        10 => Some(9), // Start    -> Start
        11 => Some(10), // L3      -> Left Thumb (RB cymbal flag)
        12 => Some(11), // R3      -> Right Thumb (RB pad flag)
        13 => Some(16), // PS      -> Mode / Home
        _ => None,
    }
}

/// Apply a 4-way/8-way HID Hat Switch (`0..=7`, centered = 8 or out of range) to D-Pad buttons `[12..=15]`.
pub fn apply_hat_switch(hat: i64, buttons: &mut [f32; 17]) {
    let (up, down, left, right) = match hat {
        0 => (true, false, false, false),
        1 => (true, false, false, true),
        2 => (false, false, false, true),
        3 => (false, true, false, true),
        4 => (false, true, false, false),
        5 => (false, true, true, false),
        6 => (false, false, true, false),
        7 => (true, false, true, false),
        _ => (false, false, false, false),
    };
    buttons[12] = if up { 1.0 } else { 0.0 };
    buttons[13] = if down { 1.0 } else { 0.0 };
    buttons[14] = if left { 1.0 } else { 0.0 };
    buttons[15] = if right { 1.0 } else { 0.0 };
}

static STARTED: AtomicBool = AtomicBool::new(false);
static PADS: OnceLock<Mutex<Vec<HidInstrumentPad>>> = OnceLock::new();

fn pads_lock() -> &'static Mutex<Vec<HidInstrumentPad>> {
    PADS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn ensure_started() {
    #[cfg(target_os = "macos")]
    {
        if STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("hid-instruments-macos".into())
            .spawn(macos_hid::run_loop);
    }
}

pub fn snapshot() -> Vec<HidInstrumentPad> {
    #[cfg(target_os = "macos")]
    {
        pads_lock().lock().map(|g| g.clone()).unwrap_or_default()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

#[cfg(target_os = "macos")]
mod macos_hid {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void, CStr};
    use std::ptr;

    const K_CF_NUMBER_SINT32_TYPE: i32 = 3;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    type IOHIDManagerRef = *mut c_void;
    type IOHIDDeviceRef = *mut c_void;
    type IOHIDValueRef = *mut c_void;
    type IOHIDElementRef = *mut c_void;

    type IOHIDDeviceCallback =
        unsafe extern "C" fn(*mut c_void, i32, *mut c_void, IOHIDDeviceRef);
    type IOHIDValueCallback =
        unsafe extern "C" fn(*mut c_void, i32, *mut c_void, IOHIDValueRef);

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOHIDManagerCreate(allocator: *const c_void, options: u32) -> IOHIDManagerRef;
        fn IOHIDManagerSetDeviceMatching(manager: IOHIDManagerRef, matching: *const c_void);
        fn IOHIDManagerRegisterDeviceMatchingCallback(
            manager: IOHIDManagerRef,
            cb: IOHIDDeviceCallback,
            ctx: *mut c_void,
        );
        fn IOHIDManagerRegisterDeviceRemovalCallback(
            manager: IOHIDManagerRef,
            cb: IOHIDDeviceCallback,
            ctx: *mut c_void,
        );
        fn IOHIDManagerRegisterInputValueCallback(
            manager: IOHIDManagerRef,
            cb: IOHIDValueCallback,
            ctx: *mut c_void,
        );
        fn IOHIDManagerScheduleWithRunLoop(
            manager: IOHIDManagerRef,
            rl: *mut c_void,
            mode: *const c_void,
        );
        fn IOHIDManagerOpen(manager: IOHIDManagerRef, options: u32) -> i32;
        fn IOHIDDeviceGetProperty(device: IOHIDDeviceRef, key: *const c_void) -> *const c_void;
        fn IOHIDValueGetElement(value: IOHIDValueRef) -> IOHIDElementRef;
        fn IOHIDValueGetIntegerValue(value: IOHIDValueRef) -> isize;
        fn IOHIDElementGetDevice(element: IOHIDElementRef) -> IOHIDDeviceRef;
        fn IOHIDElementGetUsagePage(element: IOHIDElementRef) -> u32;
        fn IOHIDElementGetUsage(element: IOHIDElementRef) -> u32;
        fn IOHIDElementGetLogicalMin(element: IOHIDElementRef) -> isize;
        fn IOHIDElementGetLogicalMax(element: IOHIDElementRef) -> isize;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopDefaultMode: *const c_void;
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            c_str: *const c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFStringGetCString(
            the_string: *const c_void,
            buffer: *mut c_char,
            buffer_size: isize,
            encoding: u32,
        ) -> u8;
        fn CFNumberGetValue(
            number: *const c_void,
            the_type: i32,
            value_ptr: *mut c_void,
        ) -> u8;
        fn CFRelease(cf: *const c_void);
        fn CFRunLoopGetCurrent() -> *mut c_void;
        fn CFRunLoopRun();
    }

    struct DeviceEntry {
        id: String,
        axes: [f32; 4],
        buttons: [f32; 17],
    }

    struct HidState {
        devices: HashMap<usize, DeviceEntry>,
    }

    impl HidState {
        fn publish(&self) {
            let mut list: Vec<HidInstrumentPad> = self
                .devices
                .values()
                .map(|d| HidInstrumentPad {
                    id: d.id.clone(),
                    axes: d.axes,
                    buttons: d.buttons,
                })
                .collect();
            list.sort_by(|a, b| a.id.cmp(&b.id));
            if let Ok(mut guard) = pads_lock().lock() {
                *guard = list;
            }
        }
    }

    unsafe fn prop_i32(dev: IOHIDDeviceRef, key_cstr: &[u8]) -> Option<i32> {
        let cf_key = CFStringCreateWithCString(
            ptr::null(),
            key_cstr.as_ptr() as *const c_char,
            K_CF_STRING_ENCODING_UTF8,
        );
        if cf_key.is_null() {
            return None;
        }
        let val = IOHIDDeviceGetProperty(dev, cf_key);
        CFRelease(cf_key);
        if val.is_null() {
            return None;
        }
        let mut out: i32 = 0;
        if CFNumberGetValue(val, K_CF_NUMBER_SINT32_TYPE, (&mut out as *mut i32) as *mut c_void)
            != 0
        {
            Some(out)
        } else {
            None
        }
    }

    unsafe fn prop_string(dev: IOHIDDeviceRef, key_cstr: &[u8]) -> Option<String> {
        let cf_key = CFStringCreateWithCString(
            ptr::null(),
            key_cstr.as_ptr() as *const c_char,
            K_CF_STRING_ENCODING_UTF8,
        );
        if cf_key.is_null() {
            return None;
        }
        let val = IOHIDDeviceGetProperty(dev, cf_key);
        CFRelease(cf_key);
        if val.is_null() {
            return None;
        }
        let mut buf = [0i8; 256];
        if CFStringGetCString(
            val,
            buf.as_mut_ptr() as *mut c_char,
            buf.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
        ) != 0
        {
            CStr::from_ptr(buf.as_ptr() as *const c_char)
                .to_str()
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        } else {
            None
        }
    }

    unsafe extern "C" fn on_device_matched(
        ctx: *mut c_void,
        _res: i32,
        _sender: *mut c_void,
        device: IOHIDDeviceRef,
    ) {
        let state = &mut *(ctx as *mut HidState);
        let vid = prop_i32(device, b"VendorID\0").unwrap_or(0) as u16;
        let pid = prop_i32(device, b"ProductID\0").unwrap_or(0) as u16;
        let product = prop_string(device, b"Product\0").unwrap_or_default();
        let lower = product.to_ascii_lowercase();
        let is_instrument = INSTRUMENT_VIDS.contains(&vid)
            || lower.contains("drum")
            || lower.contains("guitar")
            || lower.contains("harmonix")
            || lower.contains("rock band");
        if !is_instrument {
            return;
        }
        let name = if product.is_empty() {
            format!("USB Rhythm Controller ({vid:04x}:{pid:04x})")
        } else {
            product
        };
        state.devices.insert(
            device as usize,
            DeviceEntry {
                id: name,
                axes: [0.0; 4],
                buttons: [0.0; 17],
            },
        );
        state.publish();
    }

    unsafe extern "C" fn on_device_removed(
        ctx: *mut c_void,
        _res: i32,
        _sender: *mut c_void,
        device: IOHIDDeviceRef,
    ) {
        let state = &mut *(ctx as *mut HidState);
        if state.devices.remove(&(device as usize)).is_some() {
            state.publish();
        }
    }

    unsafe extern "C" fn on_input_value(
        ctx: *mut c_void,
        _res: i32,
        _sender: *mut c_void,
        value: IOHIDValueRef,
    ) {
        let state = &mut *(ctx as *mut HidState);
        let elem = IOHIDValueGetElement(value);
        if elem.is_null() {
            return;
        }
        let dev = IOHIDElementGetDevice(elem) as usize;
        let Some(entry) = state.devices.get_mut(&dev) else {
            return;
        };
        let page = IOHIDElementGetUsagePage(elem);
        let usage = IOHIDElementGetUsage(elem);
        let raw = IOHIDValueGetIntegerValue(value) as i64;
        let mut changed = false;

        if page == 0x09 {
            if let Some(idx) = ps3_button_to_web_index(usage) {
                let next = if raw != 0 { 1.0 } else { 0.0 };
                if (entry.buttons[idx] - next).abs() > 1e-4 {
                    entry.buttons[idx] = next;
                    changed = true;
                }
            }
        } else if page == 0x01 {
            if usage == 0x39 {
                let before = [
                    entry.buttons[12],
                    entry.buttons[13],
                    entry.buttons[14],
                    entry.buttons[15],
                ];
                apply_hat_switch(raw, &mut entry.buttons);
                let after = [
                    entry.buttons[12],
                    entry.buttons[13],
                    entry.buttons[14],
                    entry.buttons[15],
                ];
                changed = before != after;
            } else {
                let axis_idx = match usage {
                    0x30 => Some(0),
                    0x31 => Some(1),
                    0x32 => Some(2),
                    0x35 => Some(3),
                    _ => None,
                };
                if let Some(idx) = axis_idx {
                    let lo = IOHIDElementGetLogicalMin(elem) as f64;
                    let hi = IOHIDElementGetLogicalMax(elem) as f64;
                    if hi > lo {
                        let norm = (((raw as f64 - lo) / (hi - lo)) * 2.0 - 1.0).clamp(-1.0, 1.0)
                            as f32;
                        if (entry.axes[idx] - norm).abs() > 0.005 {
                            entry.axes[idx] = norm;
                            changed = true;
                        }
                    }
                }
            }
        }

        if changed {
            state.publish();
        }
    }

    pub fn run_loop() {
        unsafe {
            let mgr = IOHIDManagerCreate(ptr::null(), 0);
            if mgr.is_null() {
                return;
            }
            IOHIDManagerSetDeviceMatching(mgr, ptr::null());
            let mut state = Box::new(HidState {
                devices: HashMap::new(),
            });
            let ctx = (&mut *state as *mut HidState) as *mut c_void;
            IOHIDManagerRegisterDeviceMatchingCallback(mgr, on_device_matched, ctx);
            IOHIDManagerRegisterDeviceRemovalCallback(mgr, on_device_removed, ctx);
            IOHIDManagerRegisterInputValueCallback(mgr, on_input_value, ctx);
            IOHIDManagerScheduleWithRunLoop(mgr, CFRunLoopGetCurrent(), kCFRunLoopDefaultMode);
            if IOHIDManagerOpen(mgr, 0) != 0 {
                return;
            }
            CFRunLoopRun();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_ps3_harmonix_drum_kit_to_encore_drum_defaults() {
        // Kick pedal = L1 (HID 5) -> button 4
        assert_eq!(ps3_button_to_web_index(5), Some(4));
        // Red pad = Circle (HID 3) -> button 1
        assert_eq!(ps3_button_to_web_index(3), Some(1));
        // Yellow pad = Triangle (HID 4) -> button 3
        assert_eq!(ps3_button_to_web_index(4), Some(3));
        // Blue pad = Square (HID 1) -> button 2
        assert_eq!(ps3_button_to_web_index(1), Some(2));
        // Green pad = Cross (HID 2) -> button 0
        assert_eq!(ps3_button_to_web_index(2), Some(0));
        // Star power = Select (HID 9) -> button 8
        assert_eq!(ps3_button_to_web_index(9), Some(8));

        let mut btns = [0.0f32; 17];
        apply_hat_switch(4, &mut btns); // Down
        assert_eq!(btns[13], 1.0);
        assert_eq!(btns[12], 0.0);
        apply_hat_switch(8, &mut btns); // Centered
        assert_eq!(btns[13], 0.0);
    }

    #[test]
    #[ignore]
    fn live_harmonix_drums_smoke() {
        ensure_started();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let pads = snapshot();
        println!("LIVE HID INSTRUMENTS: {:?}", pads.iter().map(|p| &p.id).collect::<Vec<_>>());
        assert!(!pads.is_empty(), "Expected Harmonix PS3 Drum Kit to be detected");
    }
}
