//! Native Local Emulator + Drop-In Online Rollback Netplay engine for Tawks & Forma.
//!
//! Zero video streaming: every player runs the pinned `libretro` core + SHA-256-verified ROM
//! locally at native 60fps and only exchanges tiny redundant controller input frames over UDP /
//! WebRTC DataChannels, plus `zstd`-compressed savestates for mid-game hot-join & desync recovery.

pub mod builtin_core;
pub mod library;
pub mod libretro;
pub mod netplay;
pub mod replay;
pub mod trophies;

use serde::{Deserialize, Serialize};

/// Standard 16-bit retro joypad bitmask matching `libretro` `RETRO_DEVICE_ID_JOYPAD_*` indices.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PadState(pub u16);

impl PadState {
    pub const B: u16 = 1 << 0;
    pub const Y: u16 = 1 << 1;
    pub const SELECT: u16 = 1 << 2;
    pub const START: u16 = 1 << 3;
    pub const UP: u16 = 1 << 4;
    pub const DOWN: u16 = 1 << 5;
    pub const LEFT: u16 = 1 << 6;
    pub const RIGHT: u16 = 1 << 7;
    pub const A: u16 = 1 << 8;
    pub const X: u16 = 1 << 9;
    pub const L: u16 = 1 << 10;
    pub const R: u16 = 1 << 11;
    pub const L2: u16 = 1 << 12;
    pub const R2: u16 = 1 << 13;

    #[inline]
    pub fn set(&mut self, bit: u16, pressed: bool) {
        if pressed {
            self.0 |= bit;
        } else {
            self.0 &= !bit;
        }
    }

    #[inline]
    pub fn is_down(self, bit: u16) -> bool {
        (self.0 & bit) != 0
    }
}

/// Unified deterministic emulator core interface implemented by both dynamic `libretro` cores
/// (`.dylib`/`.so`/`.dll`) and the built-in 2-player retro test core.
pub trait EmuCore: Send {
    fn core_id(&self) -> &str;
    fn rom_title(&self) -> &str;
    fn rom_sha256(&self) -> &str;
    fn core_sha256(&self) -> &str;
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    /// Display aspect ratio (width / height) for rendering non-square console framebuffers
    /// (e.g. N64 Angrylion 640x240 -> 4:3, SNES 512x224 -> 4:3, PS1 640x240 -> 4:3).
    fn aspect_ratio(&self) -> f32 {
        self.width().max(1) as f32 / self.height().max(1) as f32
    }
    fn sample_rate(&self) -> u32;
    fn fps(&self) -> f64 {
        60.0
    }

    /// Advances the emulation by 1 frame. When `render == false` (during rollback re-simulation),
    /// video pixel conversion and audio output may be skipped for maximum rollback speed.
    fn step(&mut self, pads: &[PadState; 4], render: bool);

    /// Latest RGBA8888 framebuffer (`width * height * 4` bytes).
    fn framebuffer_rgba(&self) -> &[u8];

    /// Drains interleaved stereo `i16` PCM audio samples generated since the last call.
    fn take_audio_pcm(&mut self) -> Vec<i16>;

    /// Deterministic savestate snapshot (used for rollback ringbuffer, hot-join & desync recovery).
    fn serialize(&self) -> Vec<u8>;

    /// Restores exact emulation state from a previous `serialize()` buffer.
    fn unserialize(&mut self, data: &[u8]) -> bool;

    /// Persistent battery SRAM / Memory Card bytes (for Tawks Friend-Group Save Drives).
    fn sram_save(&self) -> Vec<u8> {
        Vec::new()
    }

    fn sram_load(&mut self, _data: &[u8]) {}

    /// Snapshot of console system RAM (`RETRO_MEMORY_SYSTEM_RAM`) for Retro Trophy RAM watches.
    fn read_system_ram(&self) -> &[u8] {
        &[]
    }

    fn reset(&mut self);
}

impl EmuCore for Box<dyn EmuCore> {
    fn core_id(&self) -> &str {
        (**self).core_id()
    }
    fn rom_title(&self) -> &str {
        (**self).rom_title()
    }
    fn rom_sha256(&self) -> &str {
        (**self).rom_sha256()
    }
    fn core_sha256(&self) -> &str {
        (**self).core_sha256()
    }
    fn width(&self) -> u32 {
        (**self).width()
    }
    fn height(&self) -> u32 {
        (**self).height()
    }
    fn aspect_ratio(&self) -> f32 {
        (**self).aspect_ratio()
    }
    fn sample_rate(&self) -> u32 {
        (**self).sample_rate()
    }
    fn fps(&self) -> f64 {
        (**self).fps()
    }
    fn step(&mut self, pads: &[PadState; 4], render: bool) {
        (**self).step(pads, render)
    }
    fn framebuffer_rgba(&self) -> &[u8] {
        (**self).framebuffer_rgba()
    }
    fn take_audio_pcm(&mut self) -> Vec<i16> {
        (**self).take_audio_pcm()
    }
    fn serialize(&self) -> Vec<u8> {
        (**self).serialize()
    }
    fn unserialize(&mut self, data: &[u8]) -> bool {
        (**self).unserialize(data)
    }
    fn sram_save(&self) -> Vec<u8> {
        (**self).sram_save()
    }
    fn sram_load(&mut self, data: &[u8]) {
        (**self).sram_load(data)
    }
    fn read_system_ram(&self) -> &[u8] {
        (**self).read_system_ram()
    }
    fn reset(&mut self) {
        (**self).reset()
    }
}
