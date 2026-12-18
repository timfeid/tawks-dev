//! Userspace macOS Xbox 360 Wireless Gaming Receiver (`045e:0291` / `0719` / `02a9`) driver.
//!
//! Uses macOS's built-in `IOKit` + `CoreFoundation` USB interfaces (`IOUSBLib`) directly in
//! userspace — no kernel extension, no DriverKit, no SIP/AMFI changes, and no external crates.
//!
//! Supports up to 4 wireless controllers per receiver, full buttons/D-pad/sticks/triggers,
//! player quadrant LEDs, dual-motor rumble, hot-plug/unplug, and cooperative focus handoff so
//! Forma and `tawkathon-native` can share the same receiver seamlessly.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};

pub const MAX_SLOTS: usize = 4;

/// Decoded state of one Xbox 360 wireless controller slot.
///
/// Stick axes use standard hardware orientation (`lx` right-positive, `ly` up-positive,
/// `rx` right-positive, `ry` up-positive). Callers mapping to Web Gamepad API invert Y.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct X360PadState {
    pub connected: bool,
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
    pub start: bool,
    pub back: bool,
    pub left_thumb: bool,
    pub right_thumb: bool,
    pub lb: bool,
    pub rb: bool,
    pub guide: bool,
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    /// `0.0..=1.0`
    pub lt: f32,
    /// `0.0..=1.0`
    pub rt: f32,
    /// `-1.0..=1.0` (right positive)
    pub lx: f32,
    /// `-1.0..=1.0` (up positive)
    pub ly: f32,
    /// `-1.0..=1.0` (right positive)
    pub rx: f32,
    /// `-1.0..=1.0` (up positive)
    pub ry: f32,
}

impl X360PadState {
    /// Convert to Web Gamepad API standard mapping (4 axes with Y down-positive, 17 buttons `0..=1`).
    pub fn to_web_gamepad(&self) -> ([f32; 4], [f32; 17]) {
        let axes = [self.lx, -self.ly, self.rx, -self.ry];
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        let buttons = [
            b(self.a),           // 0: South (A)
            b(self.b),           // 1: East (B)
            b(self.x),           // 2: West (X)
            b(self.y),           // 3: North (Y)
            b(self.lb),          // 4: LB
            b(self.rb),          // 5: RB
            self.lt,             // 6: LT
            self.rt,             // 7: RT
            b(self.back),        // 8: Back / Select
            b(self.start),       // 9: Start
            b(self.left_thumb),  // 10: L3
            b(self.right_thumb), // 11: R3
            b(self.dpad_up),     // 12: D-Pad Up
            b(self.dpad_down),   // 13: D-Pad Down
            b(self.dpad_left),   // 14: D-Pad Left
            b(self.dpad_right),  // 15: D-Pad Right
            b(self.guide),       // 16: Guide / Mode
        ];
        (axes, buttons)
    }
}

/// Actions requested by `parse_wireless_packet` (e.g. light up the player quadrant LED).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacketEffect {
    None,
    Connected,
    Disconnected,
}

fn norm_i16(raw: i16) -> f32 {
    if raw >= 0 {
        (raw as f32 / 32767.0).clamp(0.0, 1.0)
    } else {
        (raw as f32 / 32768.0).clamp(-1.0, 0.0)
    }
}

/// Decode a raw Xbox 360 wireless receiver interrupt IN packet into `state`.
///
/// Wire format matches Linux `drivers/input/joystick/xpad.c` (`xpad360w_process_packet`).
pub fn parse_wireless_packet(data: &[u8], state: &mut X360PadState) -> PacketEffect {
    if data.len() < 2 {
        return PacketEffect::None;
    }

    let mut effect = PacketEffect::None;

    // Presence status packet: byte 0 bit 3 = connection state changed; byte 1 bit 7 = present.
    if (data[0] & 0x08) != 0 {
        let present = (data[1] & 0x80) != 0;
        if present && !state.connected {
            state.connected = true;
            effect = PacketEffect::Connected;
        } else if !present && state.connected {
            *state = X360PadState::default();
            return PacketEffect::Disconnected;
        }
    }

    // Standard input packet: byte 1 == 0x01, wired-360 report starts at byte 4 (data[4] == 0x00).
    if data[1] == 0x01 && data.len() >= 18 && data[4] == 0x00 {
        let p = &data[4..];
        let d0 = p[2];
        let d1 = p[3];
        if !state.connected {
            state.connected = true;
            effect = PacketEffect::Connected;
        }
        state.dpad_up = (d0 & 0x01) != 0;
        state.dpad_down = (d0 & 0x02) != 0;
        state.dpad_left = (d0 & 0x04) != 0;
        state.dpad_right = (d0 & 0x08) != 0;
        state.start = (d0 & 0x10) != 0;
        state.back = (d0 & 0x20) != 0;
        state.left_thumb = (d0 & 0x40) != 0;
        state.right_thumb = (d0 & 0x80) != 0;

        state.lb = (d1 & 0x01) != 0;
        state.rb = (d1 & 0x02) != 0;
        state.guide = (d1 & 0x04) != 0;
        state.a = (d1 & 0x10) != 0;
        state.b = (d1 & 0x20) != 0;
        state.x = (d1 & 0x40) != 0;
        state.y = (d1 & 0x80) != 0;

        state.lt = (p[4] as f32 / 255.0).clamp(0.0, 1.0);
        state.rt = (p[5] as f32 / 255.0).clamp(0.0, 1.0);
        state.lx = norm_i16(i16::from_le_bytes([p[6], p[7]]));
        state.ly = norm_i16(i16::from_le_bytes([p[8], p[9]]));
        state.rx = norm_i16(i16::from_le_bytes([p[10], p[11]]));
        state.ry = norm_i16(i16::from_le_bytes([p[12], p[13]]));
    }

    effect
}

static STARTED: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(true);
static SLOTS: OnceLock<Mutex<[X360PadState; MAX_SLOTS]>> = OnceLock::new();
static RUMBLE: OnceLock<Mutex<[Option<(u8, u8)>; MAX_SLOTS]>> = OnceLock::new();

fn slots_lock() -> &'static Mutex<[X360PadState; MAX_SLOTS]> {
    SLOTS.get_or_init(|| Mutex::new([X360PadState::default(); MAX_SLOTS]))
}

fn rumble_lock() -> &'static Mutex<[Option<(u8, u8)>; MAX_SLOTS]> {
    RUMBLE.get_or_init(|| Mutex::new([None; MAX_SLOTS]))
}

/// Start the macOS background USB reader thread (no-op on non-macOS platforms).
pub fn ensure_started() {
    #[cfg(target_os = "macos")]
    {
        if STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("x360w-macos".into())
            .spawn(macos_usb::run_loop);
    }
}

/// Control whether this process should claim the exclusive macOS USB receiver handle.
///
/// Setting `false` when the app window loses focus (or while launching a child game) releases
/// the receiver within ~50ms so Forma and `tawkathon-native` can share one dongle cleanly.
pub fn set_active(active: bool) {
    ACTIVE.store(active, Ordering::Relaxed);
}

/// Snapshot all 4 wireless slots.
pub fn snapshot() -> [X360PadState; MAX_SLOTS] {
    #[cfg(target_os = "macos")]
    {
        slots_lock().lock().map(|g| *g).unwrap_or_default()
    }
    #[cfg(not(target_os = "macos"))]
    {
        [X360PadState::default(); MAX_SLOTS]
    }
}

/// Queue a dual-motor rumble command (`0.0..=1.0`) for one wireless slot (`0..4`).
pub fn set_rumble(slot: usize, strong: f32, weak: f32) {
    #[cfg(target_os = "macos")]
    {
        if slot >= MAX_SLOTS {
            return;
        }
        let s = (strong.clamp(0.0, 1.0) * 255.0).round() as u8;
        let w = (weak.clamp(0.0, 1.0) * 255.0).round() as u8;
        if let Ok(mut g) = rumble_lock().lock() {
            g[slot] = Some((s, w));
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (slot, strong, weak);
    }
}

#[cfg(target_os = "macos")]
mod macos_usb {
    use super::*;
    use std::ffi::{c_char, c_void};
    use std::ptr;
    use std::time::{Duration, Instant};

    const VID_MICROSOFT: u16 = 0x045e;
    const RECEIVER_PIDS: [u16; 3] = [0x0291, 0x0719, 0x02a9];

    const K_IO_RETURN_SUCCESS: i32 = 0;
    const K_IO_RETURN_ABORTED: i32 = -536870165; // 0xe00002eb
    const K_USB_IN: u8 = 1;
    const K_USB_OUT: u8 = 0;
    const K_IO_USB_FIND_INTERFACE_DONT_CARE: u16 = 0xFFFF;

    // SDK-verified UUIDs from <IOKit/usb/IOUSBLib.h> & <IOKit/IOCFPlugIn.h>.
    const UUID_USB_DEVICE_USER_CLIENT: [u8; 16] = [
        157, 199, 183, 128, 158, 192, 17, 212, 165, 79, 0, 10, 39, 5, 40, 97,
    ];
    const UUID_USB_INTERFACE_USER_CLIENT: [u8; 16] = [
        45, 151, 134, 198, 158, 243, 17, 212, 173, 81, 0, 10, 39, 5, 40, 97,
    ];
    const UUID_IOCF_PLUGIN: [u8; 16] = [
        194, 68, 232, 88, 16, 156, 17, 212, 145, 212, 0, 80, 228, 198, 66, 111,
    ];
    const UUID_USB_DEVICE_182: [u8; 16] = [
        21, 47, 196, 150, 72, 145, 17, 213, 157, 82, 0, 10, 39, 128, 30, 134,
    ];
    const UUID_USB_INTERFACE_190: [u8; 16] = [
        143, 219, 132, 85, 116, 166, 17, 214, 151, 177, 0, 48, 101, 211, 96, 142,
    ];

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CFUUIDBytes {
        bytes: [u8; 16],
    }

    #[repr(C)]
    struct IOUSBFindInterfaceRequest {
        b_interface_class: u16,
        b_interface_sub_class: u16,
        b_interface_protocol: u16,
        b_alternate_setting: u16,
    }

    type IOAsyncCallback1 = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOServiceMatching(name: *const c_char) -> *mut c_void;
        fn IOServiceGetMatchingServices(
            main_port: u32,
            matching: *mut c_void,
            existing: *mut u32,
        ) -> i32;
        fn IOIteratorNext(iterator: u32) -> u32;
        fn IOObjectRelease(object: u32) -> i32;
        fn IOCreatePlugInInterfaceForService(
            service: u32,
            plugin_type: *const c_void,
            interface_type: *const c_void,
            the_interface: *mut *mut *mut c_void,
            the_score: *mut i32,
        ) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopDefaultMode: *const c_void;
        fn CFUUIDCreateFromUUIDBytes(alloc: *const c_void, bytes: CFUUIDBytes) -> *const c_void;
        fn CFRelease(cf: *const c_void);
        fn CFRunLoopGetCurrent() -> *mut c_void;
        fn CFRunLoopAddSource(rl: *mut c_void, source: *mut c_void, mode: *const c_void);
        fn CFRunLoopRemoveSource(rl: *mut c_void, source: *mut c_void, mode: *const c_void);
        fn CFRunLoopRunInMode(
            mode: *const c_void,
            seconds: f64,
            return_after_source_handled: u8,
        ) -> i32;
    }

    #[inline]
    unsafe fn vtable_fn(obj: *mut *mut c_void, slot: usize) -> *const c_void {
        let vtable = *obj as *const *const c_void;
        *vtable.add(slot)
    }

    unsafe fn com_query_interface(
        plug: *mut *mut c_void,
        uuid: [u8; 16],
        out: *mut *mut *mut c_void,
    ) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, CFUUIDBytes, *mut *mut c_void) -> i32 =
            std::mem::transmute(vtable_fn(plug, 1));
        f(plug as *mut c_void, CFUUIDBytes { bytes: uuid }, out as *mut *mut c_void)
    }

    unsafe fn com_release(obj: *mut *mut c_void) {
        let f: unsafe extern "C" fn(*mut c_void) -> u32 = std::mem::transmute(vtable_fn(obj, 3));
        f(obj as *mut c_void);
    }

    unsafe fn dev_get_vendor(dev: *mut *mut c_void, out: *mut u16) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, *mut u16) -> i32 =
            std::mem::transmute(vtable_fn(dev, 13));
        f(dev as *mut c_void, out)
    }

    unsafe fn dev_get_product(dev: *mut *mut c_void, out: *mut u16) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, *mut u16) -> i32 =
            std::mem::transmute(vtable_fn(dev, 14));
        f(dev as *mut c_void, out)
    }

    unsafe fn dev_open(dev: *mut *mut c_void) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void) -> i32 = std::mem::transmute(vtable_fn(dev, 8));
        f(dev as *mut c_void)
    }

    unsafe fn dev_close(dev: *mut *mut c_void) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void) -> i32 = std::mem::transmute(vtable_fn(dev, 9));
        f(dev as *mut c_void)
    }

    unsafe fn dev_get_config_desc(dev: *mut *mut c_void, idx: u8, out: *mut *const u8) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, u8, *mut *const u8) -> i32 =
            std::mem::transmute(vtable_fn(dev, 21));
        f(dev as *mut c_void, idx, out)
    }

    unsafe fn dev_get_config(dev: *mut *mut c_void, out: *mut u8) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, *mut u8) -> i32 =
            std::mem::transmute(vtable_fn(dev, 22));
        f(dev as *mut c_void, out)
    }

    unsafe fn dev_set_config(dev: *mut *mut c_void, cfg: u8) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, u8) -> i32 =
            std::mem::transmute(vtable_fn(dev, 23));
        f(dev as *mut c_void, cfg)
    }

    unsafe fn dev_create_interface_iter(
        dev: *mut *mut c_void,
        req: *mut IOUSBFindInterfaceRequest,
        iter: *mut u32,
    ) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, *mut IOUSBFindInterfaceRequest, *mut u32) -> i32 =
            std::mem::transmute(vtable_fn(dev, 28));
        f(dev as *mut c_void, req, iter)
    }

    unsafe fn intf_create_async_source(intf: *mut *mut c_void, src: *mut *mut c_void) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(vtable_fn(intf, 4));
        f(intf as *mut c_void, src)
    }

    unsafe fn intf_open(intf: *mut *mut c_void) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void) -> i32 = std::mem::transmute(vtable_fn(intf, 8));
        f(intf as *mut c_void)
    }

    unsafe fn intf_close(intf: *mut *mut c_void) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void) -> i32 = std::mem::transmute(vtable_fn(intf, 9));
        f(intf as *mut c_void)
    }

    unsafe fn intf_get_num_endpoints(intf: *mut *mut c_void, out: *mut u8) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, *mut u8) -> i32 =
            std::mem::transmute(vtable_fn(intf, 19));
        f(intf as *mut c_void, out)
    }

    unsafe fn intf_get_pipe_props(
        intf: *mut *mut c_void,
        pipe: u8,
        dir: *mut u8,
        num: *mut u8,
        ttype: *mut u8,
        maxpkt: *mut u16,
        interval: *mut u8,
    ) -> i32 {
        let f: unsafe extern "C" fn(
            *mut c_void,
            u8,
            *mut u8,
            *mut u8,
            *mut u8,
            *mut u16,
            *mut u8,
        ) -> i32 = std::mem::transmute(vtable_fn(intf, 26));
        f(intf as *mut c_void, pipe, dir, num, ttype, maxpkt, interval)
    }

    unsafe fn intf_abort_pipe(intf: *mut *mut c_void, pipe: u8) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, u8) -> i32 =
            std::mem::transmute(vtable_fn(intf, 28));
        f(intf as *mut c_void, pipe)
    }

    unsafe fn intf_write_pipe(
        intf: *mut *mut c_void,
        pipe: u8,
        buf: *const u8,
        size: u32,
    ) -> i32 {
        let f: unsafe extern "C" fn(*mut c_void, u8, *const c_void, u32) -> i32 =
            std::mem::transmute(vtable_fn(intf, 32));
        f(intf as *mut c_void, pipe, buf as *const c_void, size)
    }

    unsafe fn intf_read_pipe_async(
        intf: *mut *mut c_void,
        pipe: u8,
        buf: *mut u8,
        size: u32,
        cb: IOAsyncCallback1,
        refcon: *mut c_void,
    ) -> i32 {
        let f: unsafe extern "C" fn(
            *mut c_void,
            u8,
            *mut c_void,
            u32,
            IOAsyncCallback1,
            *mut c_void,
        ) -> i32 = std::mem::transmute(vtable_fn(intf, 33));
        f(intf as *mut c_void, pipe, buf as *mut c_void, size, cb, refcon)
    }

    struct SlotHandle {
        slot: usize,
        intf: *mut *mut c_void,
        source: *mut c_void,
        in_pipe: u8,
        out_pipe: u8,
        buf: [u8; 32],
        state: X360PadState,
        failed: bool,
        last_rumble_at: Option<Instant>,
    }

    unsafe fn send_led(intf: *mut *mut c_void, out_pipe: u8, slot: usize) {
        if out_pipe == 0 {
            return;
        }
        // 0x46..=0x49 = solid quadrant LED for player 1..4.
        let cmd: [u8; 12] = [0x00, 0x00, 0x08, (0x46 + (slot as u8 & 0x03)), 0, 0, 0, 0, 0, 0, 0, 0];
        let _ = intf_write_pipe(intf, out_pipe, cmd.as_ptr(), cmd.len() as u32);
    }

    unsafe fn send_rumble_cmd(intf: *mut *mut c_void, out_pipe: u8, strong: u8, weak: u8) {
        if out_pipe == 0 {
            return;
        }
        let cmd: [u8; 12] = [0x00, 0x01, 0x0F, 0xC0, 0x00, strong, weak, 0, 0, 0, 0, 0];
        let _ = intf_write_pipe(intf, out_pipe, cmd.as_ptr(), cmd.len() as u32);
    }

    unsafe extern "C" fn on_pipe_read(refcon: *mut c_void, result: i32, arg0: *mut c_void) {
        let ctx = &mut *(refcon as *mut SlotHandle);
        if result == K_IO_RETURN_ABORTED {
            return;
        }
        if result != K_IO_RETURN_SUCCESS {
            ctx.failed = true;
            return;
        }
        let len = (arg0 as usize).min(ctx.buf.len());
        let effect = parse_wireless_packet(&ctx.buf[..len], &mut ctx.state);
        if effect == PacketEffect::Connected {
            send_led(ctx.intf, ctx.out_pipe, ctx.slot);
        }
        if let Ok(mut guard) = slots_lock().lock() {
            guard[ctx.slot] = ctx.state;
        }
        let rk = intf_read_pipe_async(
            ctx.intf,
            ctx.in_pipe,
            ctx.buf.as_mut_ptr(),
            ctx.buf.len() as u32,
            on_pipe_read,
            refcon,
        );
        if rk != K_IO_RETURN_SUCCESS {
            ctx.failed = true;
        }
    }

    unsafe fn open_receiver() -> Option<(*mut *mut c_void, Vec<Box<SlotHandle>>)> {
        let matching = IOServiceMatching(b"IOUSBDevice\0".as_ptr() as *const c_char);
        if matching.is_null() {
            return None;
        }
        let mut iter: u32 = 0;
        if IOServiceGetMatchingServices(0, matching, &mut iter) != K_IO_RETURN_SUCCESS {
            return None;
        }

        let dev_type_uuid = CFUUIDCreateFromUUIDBytes(
            ptr::null(),
            CFUUIDBytes { bytes: UUID_USB_DEVICE_USER_CLIENT },
        );
        let intf_type_uuid = CFUUIDCreateFromUUIDBytes(
            ptr::null(),
            CFUUIDBytes { bytes: UUID_USB_INTERFACE_USER_CLIENT },
        );
        let plugin_uuid =
            CFUUIDCreateFromUUIDBytes(ptr::null(), CFUUIDBytes { bytes: UUID_IOCF_PLUGIN });

        let mut chosen_dev: *mut *mut c_void = ptr::null_mut();
        let mut handles: Vec<Box<SlotHandle>> = Vec::new();

        loop {
            let service = IOIteratorNext(iter);
            if service == 0 {
                break;
            }
            let mut plug: *mut *mut c_void = ptr::null_mut();
            let mut score: i32 = 0;
            let kr = IOCreatePlugInInterfaceForService(
                service,
                dev_type_uuid,
                plugin_uuid,
                &mut plug,
                &mut score,
            );
            IOObjectRelease(service);
            if kr != K_IO_RETURN_SUCCESS || plug.is_null() {
                continue;
            }
            let mut udev: *mut *mut c_void = ptr::null_mut();
            let qk = com_query_interface(plug, UUID_USB_DEVICE_182, &mut udev);
            com_release(plug);
            if qk != 0 || udev.is_null() {
                continue;
            }

            let mut vid: u16 = 0;
            let mut pid: u16 = 0;
            let _ = dev_get_vendor(udev, &mut vid);
            let _ = dev_get_product(udev, &mut pid);
            if vid != VID_MICROSOFT || !RECEIVER_PIDS.contains(&pid) {
                com_release(udev);
                continue;
            }
            if dev_open(udev) != K_IO_RETURN_SUCCESS {
                com_release(udev);
                continue;
            }

            let mut cfg_desc: *const u8 = ptr::null();
            if dev_get_config_desc(udev, 0, &mut cfg_desc) == K_IO_RETURN_SUCCESS
                && !cfg_desc.is_null()
            {
                let wanted_cfg = *cfg_desc.add(5); // bConfigurationValue
                let mut cur_cfg: u8 = 0;
                let _ = dev_get_config(udev, &mut cur_cfg);
                if cur_cfg != wanted_cfg {
                    let _ = dev_set_config(udev, wanted_cfg);
                }
            }

            let mut req = IOUSBFindInterfaceRequest {
                b_interface_class: 0xFF,
                b_interface_sub_class: 0x5D,
                b_interface_protocol: 0x81,
                b_alternate_setting: K_IO_USB_FIND_INTERFACE_DONT_CARE,
            };
            let mut iiter: u32 = 0;
            if dev_create_interface_iter(udev, &mut req, &mut iiter) == K_IO_RETURN_SUCCESS {
                let rl = CFRunLoopGetCurrent();
                loop {
                    let isvc = IOIteratorNext(iiter);
                    if isvc == 0 || handles.len() >= MAX_SLOTS {
                        if isvc != 0 {
                            IOObjectRelease(isvc);
                        }
                        break;
                    }
                    let mut iplug: *mut *mut c_void = ptr::null_mut();
                    let ik = IOCreatePlugInInterfaceForService(
                        isvc,
                        intf_type_uuid,
                        plugin_uuid,
                        &mut iplug,
                        &mut score,
                    );
                    IOObjectRelease(isvc);
                    if ik != K_IO_RETURN_SUCCESS || iplug.is_null() {
                        continue;
                    }
                    let mut intf: *mut *mut c_void = ptr::null_mut();
                    let qik = com_query_interface(iplug, UUID_USB_INTERFACE_190, &mut intf);
                    com_release(iplug);
                    if qik != 0 || intf.is_null() {
                        continue;
                    }
                    if intf_open(intf) != K_IO_RETURN_SUCCESS {
                        com_release(intf);
                        continue;
                    }

                    let mut num_ep: u8 = 0;
                    let _ = intf_get_num_endpoints(intf, &mut num_ep);
                    let mut in_pipe = 0u8;
                    let mut out_pipe = 0u8;
                    for p in 1..=num_ep {
                        let (mut dir, mut num, mut ttype, mut interval) = (0u8, 0u8, 0u8, 0u8);
                        let mut maxpkt = 0u16;
                        if intf_get_pipe_props(
                            intf,
                            p,
                            &mut dir,
                            &mut num,
                            &mut ttype,
                            &mut maxpkt,
                            &mut interval,
                        ) == K_IO_RETURN_SUCCESS
                        {
                            if dir == K_USB_IN && in_pipe == 0 {
                                in_pipe = p;
                            } else if dir == K_USB_OUT && out_pipe == 0 {
                                out_pipe = p;
                            }
                        }
                    }

                    let mut source: *mut c_void = ptr::null_mut();
                    if in_pipe == 0
                        || intf_create_async_source(intf, &mut source) != K_IO_RETURN_SUCCESS
                        || source.is_null()
                    {
                        let _ = intf_close(intf);
                        com_release(intf);
                        continue;
                    }
                    CFRunLoopAddSource(rl, source, kCFRunLoopDefaultMode);

                    let slot = handles.len();
                    let mut handle = Box::new(SlotHandle {
                        slot,
                        intf,
                        source,
                        in_pipe,
                        out_pipe,
                        buf: [0u8; 32],
                        state: X360PadState::default(),
                        failed: false,
                        last_rumble_at: None,
                    });
                    let ptr_ctx = (&mut *handle as *mut SlotHandle) as *mut c_void;
                    if intf_read_pipe_async(
                        intf,
                        in_pipe,
                        handle.buf.as_mut_ptr(),
                        handle.buf.len() as u32,
                        on_pipe_read,
                        ptr_ctx,
                    ) != K_IO_RETURN_SUCCESS
                    {
                        CFRunLoopRemoveSource(rl, source, kCFRunLoopDefaultMode);
                        CFRelease(source);
                        let _ = intf_close(intf);
                        com_release(intf);
                        continue;
                    }
                    // Query current wireless presence immediately so already-paired pads appear.
                    if out_pipe != 0 {
                        let query: [u8; 12] = [0x08, 0x00, 0x0F, 0xC0, 0, 0, 0, 0, 0, 0, 0, 0];
                        let _ = intf_write_pipe(intf, out_pipe, query.as_ptr(), query.len() as u32);
                    }
                    handles.push(handle);
                }
                IOObjectRelease(iiter);
            }

            if !handles.is_empty() {
                chosen_dev = udev;
                break;
            }
            let _ = dev_close(udev);
            com_release(udev);
        }

        IOObjectRelease(iter);
        CFRelease(dev_type_uuid);
        CFRelease(intf_type_uuid);
        CFRelease(plugin_uuid);

        if chosen_dev.is_null() {
            None
        } else {
            Some((chosen_dev, handles))
        }
    }

    unsafe fn close_receiver(dev: *mut *mut c_void, mut handles: Vec<Box<SlotHandle>>) {
        let rl = CFRunLoopGetCurrent();
        for h in handles.drain(..) {
            if h.out_pipe != 0 && h.last_rumble_at.is_some() {
                send_rumble_cmd(h.intf, h.out_pipe, 0, 0);
            }
            let _ = intf_abort_pipe(h.intf, h.in_pipe);
            CFRunLoopRemoveSource(rl, h.source, kCFRunLoopDefaultMode);
            CFRelease(h.source);
            let _ = intf_close(h.intf);
            com_release(h.intf);
        }
        let _ = dev_close(dev);
        com_release(dev);
    }

    fn clear_slots() {
        if let Ok(mut g) = slots_lock().lock() {
            *g = [X360PadState::default(); MAX_SLOTS];
        }
    }

    pub fn run_loop() {
        loop {
            if !ACTIVE.load(Ordering::Relaxed) {
                clear_slots();
                std::thread::sleep(Duration::from_millis(120));
                continue;
            }
            let Some((dev, mut handles)) = (unsafe { open_receiver() }) else {
                clear_slots();
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            };

            loop {
                if !ACTIVE.load(Ordering::Relaxed) || handles.iter().any(|h| h.failed) {
                    break;
                }
                unsafe {
                    CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, 0);
                }
                // Apply any queued rumble commands and auto-stop rumble after 420ms.
                let pending = rumble_lock()
                    .lock()
                    .map(|mut g| {
                        let out = *g;
                        *g = [None; MAX_SLOTS];
                        out
                    })
                    .unwrap_or([None; MAX_SLOTS]);
                let now = Instant::now();
                for h in handles.iter_mut() {
                    if let Some((strong, weak)) = pending[h.slot] {
                        unsafe {
                            send_rumble_cmd(h.intf, h.out_pipe, strong, weak);
                        }
                        h.last_rumble_at = if strong > 0 || weak > 0 { Some(now) } else { None };
                    } else if let Some(at) = h.last_rumble_at {
                        if now.duration_since(at) > Duration::from_millis(420) {
                            unsafe {
                                send_rumble_cmd(h.intf, h.out_pipe, 0, 0);
                            }
                            h.last_rumble_at = None;
                        }
                    }
                }
            }

            unsafe {
                close_receiver(dev, handles);
            }
            clear_slots();
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_presence_and_standard_input_packets() {
        let mut st = X360PadState::default();
        assert_eq!(parse_wireless_packet(&[0x08, 0x80], &mut st), PacketEffect::Connected);
        assert!(st.connected);

        // Standard 29-byte wireless report: A + LB + DPadUp + LT=255 + LX=+32767 + LY=+32767.
        let mut pkt = [0u8; 29];
        pkt[1] = 0x01;
        pkt[3] = 0xF0;
        pkt[4] = 0x00;
        pkt[5] = 0x13;
        pkt[6] = 0x01 | 0x10; // DPadUp | Start
        pkt[7] = 0x01 | 0x10; // LB | A
        pkt[8] = 255; // LT
        pkt[9] = 128; // RT
        pkt[10..12].copy_from_slice(&32767i16.to_le_bytes()); // LX = +1.0
        pkt[12..14].copy_from_slice(&32767i16.to_le_bytes()); // LY = +1.0 (up)
        pkt[14..16].copy_from_slice(&(-32768i16).to_le_bytes()); // RX = -1.0
        pkt[16..18].copy_from_slice(&(-32768i16).to_le_bytes()); // RY = -1.0 (down)

        assert_eq!(parse_wireless_packet(&pkt, &mut st), PacketEffect::None);
        assert!(st.a && st.lb && st.dpad_up && st.start);
        assert!(!st.b && !st.x && !st.y && !st.rb);
        assert!((st.lt - 1.0).abs() < 0.01);
        assert!((st.rt - 0.502).abs() < 0.01);
        assert!((st.lx - 1.0).abs() < 0.001);
        assert!((st.ly - 1.0).abs() < 0.001);
        assert!((st.rx + 1.0).abs() < 0.001);
        assert!((st.ry + 1.0).abs() < 0.001);

        let (axes, buttons) = st.to_web_gamepad();
        assert!((axes[0] - 1.0).abs() < 0.001);
        assert!((axes[1] + 1.0).abs() < 0.001, "Web Gamepad Y is down-positive");
        assert_eq!(buttons[0], 1.0); // A
        assert_eq!(buttons[4], 1.0); // LB
        assert_eq!(buttons[9], 1.0); // Start
        assert_eq!(buttons[12], 1.0); // DPad Up

        assert_eq!(parse_wireless_packet(&[0x08, 0x00], &mut st), PacketEffect::Disconnected);
        assert!(!st.connected);
        assert!(!st.a);
    }

    #[test]
    #[ignore]
    fn live_hardware_receiver_smoke() {
        ensure_started();
        set_active(true);
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let snap = snapshot();
        for (i, st) in snap.iter().enumerate() {
            if st.connected {
                println!(
                    "LIVE X360W slot {}: A={} B={} X={} Y={} LT={:.2} RT={:.2} L=({:.2},{:.2}) R=({:.2},{:.2})",
                    i + 1, st.a, st.b, st.x, st.y, st.lt, st.rt, st.lx, st.ly, st.rx, st.ry
                );
            }
        }
        set_active(false);
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
}
