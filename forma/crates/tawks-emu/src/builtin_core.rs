//! Built-in 100% deterministic 60fps 2-player Retro Arcade core ("Hyper Puck '94").
//!
//! Implements `EmuCore` with crisp `320x200` RGBA8888 pixel output, 48 kHz retro synth PCM audio,
//! exact binary `serialize()` / `unserialize()` savestates, and SRAM high-score persistence so
//! local play, online rollback netplay, and mid-game hot-join work immediately out of the box.

use crate::{EmuCore, PadState};

pub const BUILTIN_W: u32 = 320;
pub const BUILTIN_H: u32 = 200;
pub const BUILTIN_SAMPLE_RATE: u32 = 48_000;
pub const BUILTIN_CORE_ID: &str = "tawks-hyperpuck-builtin";
pub const BUILTIN_CORE_SHA256: &str = "builtin-hyperpuck-v1-deterministic";
pub const BUILTIN_ROM_SHA256: &str = "rom-hyperpuck-94-official-v1";

#[derive(Clone, Debug, PartialEq)]
struct SimState {
    frame: u64,
    // Fixed-point 1/256 px coordinates for 100% cross-CPU determinism (macOS arm64 <-> Windows x64!)
    p1_x: i32,
    p1_y: i32,
    p1_dash: u8,
    p2_x: i32,
    p2_y: i32,
    p2_dash: u8,
    puck_x: i32,
    puck_y: i32,
    puck_vx: i32,
    puck_vy: i32,
    score_p1: u16,
    score_p2: u16,
    serve_timer: u16,
    hit_flash: u8,
    goal_flash: u8,
    p2_ai: bool,
    rng: u32,
}

impl Default for SimState {
    fn default() -> Self {
        Self {
            frame: 0,
            p1_x: 42 * 256,
            p1_y: 100 * 256,
            p1_dash: 0,
            p2_x: (BUILTIN_W as i32 - 42) * 256,
            p2_y: 100 * 256,
            p2_dash: 0,
            puck_x: 160 * 256,
            puck_y: 100 * 256,
            puck_vx: 2 * 256 + 140,
            puck_vy: 256 + 80,
            score_p1: 0,
            score_p2: 0,
            serve_timer: 30,
            hit_flash: 0,
            goal_flash: 0,
            p2_ai: true,
            rng: 0x1994_CAFE,
        }
    }
}

impl SimState {
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64);
        out.extend_from_slice(&self.frame.to_le_bytes());
        for v in [
            self.p1_x,
            self.p1_y,
            self.p2_x,
            self.p2_y,
            self.puck_x,
            self.puck_y,
            self.puck_vx,
            self.puck_vy,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&self.score_p1.to_le_bytes());
        out.extend_from_slice(&self.score_p2.to_le_bytes());
        out.extend_from_slice(&self.serve_timer.to_le_bytes());
        out.push(self.p1_dash);
        out.push(self.p2_dash);
        out.push(self.hit_flash);
        out.push(self.goal_flash);
        out.push(u8::from(self.p2_ai));
        out.extend_from_slice(&self.rng.to_le_bytes());
        out
    }

    fn from_bytes(b: &[u8]) -> Option<Self> {
        if b.len() < 55 {
            return None;
        }
        let u64_at = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
        let i32_at = |o: usize| i32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let u16_at = |o: usize| u16::from_le_bytes(b[o..o + 2].try_into().unwrap());
        Some(Self {
            frame: u64_at(0),
            p1_x: i32_at(8),
            p1_y: i32_at(12),
            p2_x: i32_at(16),
            p2_y: i32_at(20),
            puck_x: i32_at(24),
            puck_y: i32_at(28),
            puck_vx: i32_at(32),
            puck_vy: i32_at(36),
            score_p1: u16_at(40),
            score_p2: u16_at(42),
            serve_timer: u16_at(44),
            p1_dash: b[46],
            p2_dash: b[47],
            hit_flash: b[48],
            goal_flash: b[49],
            p2_ai: b[50] != 0,
            rng: u32::from_le_bytes(b[51..55].try_into().ok()?),
        })
    }

    fn next_rng(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }
}

pub struct HyperPuckCore {
    state: SimState,
    fb: Vec<u8>,
    audio: Vec<i16>,
    beep_phase: f32,
    beep_freq: f32,
    beep_ticks: u8,
    high_score_p1: u16,
    ram_mirror: [u8; 64],
}

impl Default for HyperPuckCore {
    fn default() -> Self {
        let mut core = Self {
            state: SimState::default(),
            fb: vec![0u8; (BUILTIN_W * BUILTIN_H * 4) as usize],
            audio: Vec::new(),
            beep_phase: 0.0,
            beep_freq: 440.0,
            beep_ticks: 0,
            high_score_p1: 0,
            ram_mirror: [0u8; 64],
        };
        core.sync_ram_mirror();
        core.render_frame();
        core
    }
}

impl HyperPuckCore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scores(&self) -> (u16, u16) {
        (self.state.score_p1, self.state.score_p2)
    }

    pub fn frame_count(&self) -> u64 {
        self.state.frame
    }

    /// Exposes structured deterministic RAM bytes for Retro Trophy RAM watchers:
    /// - `[0..8]`: `frame` (`u64` LE)
    /// - `[8..10]`: `score_p1` (`u16` LE)
    /// - `[10..12]`: `score_p2` (`u16` LE)
    /// - `[12]`: `p1_dash` (`u8`)
    /// - `[13]`: `p2_dash` (`u8`)
    /// - `[14]`: `p2_ai` (`u8`)
    /// - `[15]`: `goal_flash` (`u8`)
    fn sync_ram_mirror(&mut self) {
        self.ram_mirror[0..8].copy_from_slice(&self.state.frame.to_le_bytes());
        self.ram_mirror[8..10].copy_from_slice(&self.state.score_p1.to_le_bytes());
        self.ram_mirror[10..12].copy_from_slice(&self.state.score_p2.to_le_bytes());
        self.ram_mirror[12] = self.state.p1_dash;
        self.ram_mirror[13] = self.state.p2_dash;
        self.ram_mirror[14] = u8::from(self.state.p2_ai);
        self.ram_mirror[15] = self.state.goal_flash;
    }

    fn trigger_beep(&mut self, freq: f32, ticks: u8) {
        self.beep_freq = freq;
        self.beep_ticks = ticks;
    }

    fn synth_audio_frame(&mut self) {
        let samples = (BUILTIN_SAMPLE_RATE / 60) as usize;
        self.audio.reserve(samples * 2);
        if self.beep_ticks == 0 {
            self.audio.resize(self.audio.len() + samples * 2, 0);
            return;
        }
        self.beep_ticks = self.beep_ticks.saturating_sub(1);
        let inc = std::f32::consts::TAU * self.beep_freq / BUILTIN_SAMPLE_RATE as f32;
        for _ in 0..samples {
            self.beep_phase = (self.beep_phase + inc) % std::f32::consts::TAU;
            // Retro square-ish wave at comfortable volume
            let v = if self.beep_phase.sin() >= 0.0 { 2600i16 } else { -2600i16 };
            self.audio.push(v);
            self.audio.push(v);
        }
    }

    fn fill_rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, col: [u8; 4]) {
        let x_start = x0.max(0).min(BUILTIN_W as i32);
        let x_end = (x0 + w).max(0).min(BUILTIN_W as i32);
        let y_start = y0.max(0).min(BUILTIN_H as i32);
        let y_end = (y0 + h).max(0).min(BUILTIN_H as i32);
        for y in y_start..y_end {
            let row = (y as u32 * BUILTIN_W * 4) as usize;
            for x in x_start..x_end {
                let i = row + (x as usize) * 4;
                self.fb[i..i + 4].copy_from_slice(&col);
            }
        }
    }

    fn draw_circle(&mut self, cx: i32, cy: i32, r: i32, col: [u8; 4]) {
        let r2 = r * r;
        let y0 = (cy - r).max(0);
        let y1 = (cy + r).min(BUILTIN_H as i32 - 1);
        let x0 = (cx - r).max(0);
        let x1 = (cx + r).min(BUILTIN_W as i32 - 1);
        for y in y0..=y1 {
            let dy = y - cy;
            let row = (y as u32 * BUILTIN_W * 4) as usize;
            for x in x0..=x1 {
                let dx = x - cx;
                if dx * dx + dy * dy <= r2 {
                    let i = row + (x as usize) * 4;
                    self.fb[i..i + 4].copy_from_slice(&col);
                }
            }
        }
    }

    fn draw_digit(&mut self, d: u16, x: i32, y: i32, s: i32, col: [u8; 4]) {
        const GLYPHS: [[u8; 5]; 10] = [
            [0b111, 0b101, 0b101, 0b101, 0b111],
            [0b010, 0b110, 0b010, 0b010, 0b111],
            [0b111, 0b001, 0b111, 0b100, 0b111],
            [0b111, 0b001, 0b111, 0b001, 0b111],
            [0b101, 0b101, 0b111, 0b001, 0b001],
            [0b111, 0b100, 0b111, 0b001, 0b111],
            [0b111, 0b100, 0b111, 0b101, 0b111],
            [0b111, 0b001, 0b010, 0b010, 0b010],
            [0b111, 0b101, 0b111, 0b101, 0b111],
            [0b111, 0b101, 0b111, 0b001, 0b111],
        ];
        let g = GLYPHS[(d % 10) as usize];
        for (ry, bits) in g.iter().enumerate() {
            for rx in 0..3 {
                if (bits & (1 << (2 - rx))) != 0 {
                    self.fill_rect(x + rx * s, y + (ry as i32) * s, s, s, col);
                }
            }
        }
    }

    fn render_frame(&mut self) {
        let bg = if self.state.goal_flash > 0 {
            [24, 42, 30, 255]
        } else {
            [11, 15, 24, 255]
        };
        for px in self.fb.chunks_exact_mut(4) {
            px.copy_from_slice(&bg);
        }

        // Ice / retro synth grid lines
        for gx in (20..BUILTIN_W as i32).step_by(20) {
            self.fill_rect(gx, 16, 1, BUILTIN_H as i32 - 32, [19, 27, 42, 255]);
        }
        for gy in (20..BUILTIN_H as i32).step_by(20) {
            self.fill_rect(10, gy, BUILTIN_W as i32 - 20, 1, [19, 27, 42, 255]);
        }

        // Arena boards & center red/neon line
        self.fill_rect(8, 12, BUILTIN_W as i32 - 16, 4, [57, 255, 20, 255]);
        self.fill_rect(8, BUILTIN_H as i32 - 16, BUILTIN_W as i32 - 16, 4, [57, 255, 20, 255]);
        // Left & right goal posts (open goal mouth y = 62..138)
        self.fill_rect(8, 16, 4, 46, [70, 166, 255, 255]);
        self.fill_rect(8, 138, 4, 46, [70, 166, 255, 255]);
        self.fill_rect(BUILTIN_W as i32 - 12, 16, 4, 46, [255, 92, 92, 255]);
        self.fill_rect(BUILTIN_W as i32 - 12, 138, 4, 46, [255, 92, 92, 255]);

        // Center divider & faceoff circle
        for dy in (20..BUILTIN_H as i32 - 20).step_by(10) {
            self.fill_rect(159, dy, 2, 5, [48, 62, 88, 255]);
        }

        // Scoreboard
        self.draw_digit(self.state.score_p1 / 10, 114, 22, 3, [70, 166, 255, 255]);
        self.draw_digit(self.state.score_p1 % 10, 126, 22, 3, [70, 166, 255, 255]);
        self.draw_digit(self.state.score_p2 / 10, 182, 22, 3, [255, 108, 108, 255]);
        self.draw_digit(self.state.score_p2 % 10, 194, 22, 3, [255, 108, 108, 255]);

        // P1 paddle (cyan-blue, glows neon green on dash!)
        let p1_col = if self.state.p1_dash > 0 {
            [57, 255, 20, 255]
        } else {
            [64, 178, 255, 255]
        };
        self.draw_circle(self.state.p1_x >> 8, self.state.p1_y >> 8, 12, p1_col);
        self.draw_circle(self.state.p1_x >> 8, self.state.p1_y >> 8, 5, [235, 248, 255, 255]);

        // P2 paddle (crimson-orange, glows gold on dash!)
        let p2_col = if self.state.p2_dash > 0 {
            [255, 220, 64, 255]
        } else {
            [255, 92, 92, 255]
        };
        self.draw_circle(self.state.p2_x >> 8, self.state.p2_y >> 8, 12, p2_col);
        self.draw_circle(self.state.p2_x >> 8, self.state.p2_y >> 8, 5, [255, 240, 235, 255]);

        // Glowing puck
        let puck_col = if self.state.hit_flash > 0 {
            [255, 255, 255, 255]
        } else {
            [57, 255, 20, 255]
        };
        self.draw_circle(self.state.puck_x >> 8, self.state.puck_y >> 8, 6, puck_col);
    }
}

impl EmuCore for HyperPuckCore {
    fn core_id(&self) -> &str {
        BUILTIN_CORE_ID
    }
    fn rom_title(&self) -> &str {
        "Hyper Puck '94 (Built-In Retro Core)"
    }
    fn rom_sha256(&self) -> &str {
        BUILTIN_ROM_SHA256
    }
    fn core_sha256(&self) -> &str {
        BUILTIN_CORE_SHA256
    }
    fn width(&self) -> u32 {
        BUILTIN_W
    }
    fn height(&self) -> u32 {
        BUILTIN_H
    }
    fn sample_rate(&self) -> u32 {
        BUILTIN_SAMPLE_RATE
    }

    fn step(&mut self, pads: &[PadState; 4], render: bool) {
        self.state.frame += 1;
        if self.state.hit_flash > 0 {
            self.state.hit_flash -= 1;
        }
        if self.state.goal_flash > 0 {
            self.state.goal_flash -= 1;
        }
        if self.state.p1_dash > 0 {
            self.state.p1_dash -= 1;
        }
        if self.state.p2_dash > 0 {
            self.state.p2_dash -= 1;
        }

        let p1 = pads[0];
        let mut p2 = pads[1];
        if p2.0 != 0 {
            // The moment a human P2 presses any button (online or local), disable P2 CPU AI!
            self.state.p2_ai = false;
        } else if self.state.p2_ai {
            // Friendly deterministic retro CPU opponent while playing solo
            let dy = self.state.puck_y - self.state.p2_y;
            if dy < -4 * 256 {
                p2.set(PadState::UP, true);
            } else if dy > 4 * 256 {
                p2.set(PadState::DOWN, true);
            }
            if self.state.puck_x > 180 * 256 && self.state.p2_x > 215 * 256 {
                p2.set(PadState::LEFT, true);
            } else if self.state.p2_x < 276 * 256 {
                p2.set(PadState::RIGHT, true);
            }
        }

        if p1.is_down(PadState::A) || p1.is_down(PadState::B) {
            if self.state.p1_dash == 0 {
                self.state.p1_dash = 10;
            }
        }
        if p2.is_down(PadState::A) || p2.is_down(PadState::B) {
            if self.state.p2_dash == 0 {
                self.state.p2_dash = 10;
            }
        }

        let spd1 = if self.state.p1_dash > 4 { 4 * 256 } else { 2 * 256 + 128 };
        let spd2 = if self.state.p2_dash > 4 { 4 * 256 } else { 2 * 256 + 128 };

        if p1.is_down(PadState::UP) { self.state.p1_y -= spd1; }
        if p1.is_down(PadState::DOWN) { self.state.p1_y += spd1; }
        if p1.is_down(PadState::LEFT) { self.state.p1_x -= spd1; }
        if p1.is_down(PadState::RIGHT) { self.state.p1_x += spd1; }

        if p2.is_down(PadState::UP) { self.state.p2_y -= spd2; }
        if p2.is_down(PadState::DOWN) { self.state.p2_y += spd2; }
        if p2.is_down(PadState::LEFT) { self.state.p2_x -= spd2; }
        if p2.is_down(PadState::RIGHT) { self.state.p2_x += spd2; }

        // Keep paddles on their halves & inside boards
        self.state.p1_x = self.state.p1_x.clamp(24 * 256, 146 * 256);
        self.state.p1_y = self.state.p1_y.clamp(28 * 256, 172 * 256);
        self.state.p2_x = self.state.p2_x.clamp(174 * 256, 296 * 256);
        self.state.p2_y = self.state.p2_y.clamp(28 * 256, 172 * 256);

        if self.state.serve_timer > 0 {
            self.state.serve_timer -= 1;
        } else {
            self.state.puck_x += self.state.puck_vx;
            self.state.puck_y += self.state.puck_vy;

            // Top / bottom wall bounce
            if self.state.puck_y < 22 * 256 {
                self.state.puck_y = 22 * 256;
                self.state.puck_vy = self.state.puck_vy.abs();
                if render { self.trigger_beep(340.0, 2); }
            } else if self.state.puck_y > 178 * 256 {
                self.state.puck_y = 178 * 256;
                self.state.puck_vy = -self.state.puck_vy.abs();
                if render { self.trigger_beep(340.0, 2); }
            }

            // Paddle collisions (integer fixed-point math)
            for (px, py, boost) in [
                (self.state.p1_x, self.state.p1_y, self.state.p1_dash > 0),
                (self.state.p2_x, self.state.p2_y, self.state.p2_dash > 0),
            ] {
                let dx = (self.state.puck_x - px) >> 4;
                let dy = (self.state.puck_y - py) >> 4;
                let dist2 = dx * dx + dy * dy;
                let min_d = 18 * 16; // 18px in 1/16 px units
                if dist2 > 0 && dist2 < min_d * min_d {
                    let dist = (dist2 as f64).sqrt().max(1.0) as i32;
                    let speed = if boost { 4 * 256 + 180 } else { 3 * 256 + 64 };
                    self.state.puck_vx = (dx * speed) / dist;
                    self.state.puck_vy = (dy * speed) / dist;
                    self.state.puck_x = px + ((dx * (min_d + 16)) / dist) * 16;
                    self.state.puck_y = py + ((dy * (min_d + 16)) / dist) * 16;
                    self.state.hit_flash = 5;
                    if render {
                        self.trigger_beep(if boost { 760.0 } else { 520.0 }, 3);
                    }
                }
            }

            // Left / right walls & goals
            let in_goal = self.state.puck_y > 62 * 256 && self.state.puck_y < 138 * 256;
            if self.state.puck_x < 18 * 256 {
                if in_goal {
                    self.state.score_p2 = self.state.score_p2.saturating_add(1);
                    self.state.goal_flash = 16;
                    self.state.serve_timer = 36;
                    self.state.puck_x = 160 * 256;
                    self.state.puck_y = 100 * 256;
                    let r = self.state.next_rng();
                    self.state.puck_vx = -(2 * 256 + 120);
                    self.state.puck_vy = ((r % 512) as i32) - 256;
                    if render { self.trigger_beep(220.0, 9); }
                } else {
                    self.state.puck_x = 18 * 256;
                    self.state.puck_vx = self.state.puck_vx.abs();
                    if render { self.trigger_beep(340.0, 2); }
                }
            } else if self.state.puck_x > (BUILTIN_W as i32 - 18) * 256 {
                if in_goal {
                    self.state.score_p1 = self.state.score_p1.saturating_add(1);
                    if self.state.score_p1 > self.high_score_p1 {
                        self.high_score_p1 = self.state.score_p1;
                    }
                    self.state.goal_flash = 16;
                    self.state.serve_timer = 36;
                    self.state.puck_x = 160 * 256;
                    self.state.puck_y = 100 * 256;
                    let r = self.state.next_rng();
                    self.state.puck_vx = 2 * 256 + 120;
                    self.state.puck_vy = ((r % 512) as i32) - 256;
                    if render { self.trigger_beep(880.0, 9); }
                } else {
                    self.state.puck_x = (BUILTIN_W as i32 - 18) * 256;
                    self.state.puck_vx = -self.state.puck_vx.abs();
                    if render { self.trigger_beep(340.0, 2); }
                }
            }
        }

        self.sync_ram_mirror();
        if render {
            self.render_frame();
            self.synth_audio_frame();
        }
    }

    fn framebuffer_rgba(&self) -> &[u8] {
        &self.fb
    }

    fn take_audio_pcm(&mut self) -> Vec<i16> {
        std::mem::take(&mut self.audio)
    }

    fn serialize(&self) -> Vec<u8> {
        self.state.to_bytes()
    }

    fn unserialize(&mut self, data: &[u8]) -> bool {
        if let Some(s) = SimState::from_bytes(data) {
            self.state = s;
            true
        } else {
            false
        }
    }

    fn sram_save(&self) -> Vec<u8> {
        self.high_score_p1.to_le_bytes().to_vec()
    }

    fn sram_load(&mut self, data: &[u8]) {
        if data.len() >= 2 {
            self.high_score_p1 = u16::from_le_bytes([data[0], data[1]]);
        }
    }

    fn read_system_ram(&self) -> &[u8] {
        &self.ram_mirror
    }

    fn reset(&mut self) {
        self.state = SimState::default();
        self.sync_ram_mirror();
        self.render_frame();
    }
}
