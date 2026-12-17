//! Deterministic Tiny Replays (`.temu`) — `<50 KB` instead of `200 MB` MP4s!
//!
//! Because `EmuCore` is 100% deterministic, an entire multi-minute 60fps match is stored as:
//! - Initial `zstd`-compressed savestate (`core.serialize()`),
//! - Run-length-encoded (RLE) 4-player pad frames `[PadState; 4]` (typical match = 2–25 KB!),
//! - Optional 5-second keyframe checkpoints in memory during playback for instant scrubbing!

use crate::{EmuCore, PadState};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const REPLAY_MAGIC: &[u8; 4] = b"TEMU";
const CHECKPOINT_INTERVAL: u64 = 300; // Every 5 seconds @ 60fps

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RleRun {
    pub count: u32,
    pub pads: [u16; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayFile {
    pub core_id: String,
    pub core_sha256: String,
    pub rom_title: String,
    pub rom_sha256: String,
    pub fps: f64,
    pub total_frames: u64,
    pub initial_state_zstd: Vec<u8>,
    pub runs: Vec<RleRun>,
}

impl ReplayFile {
    /// Encodes this replay into a compact `zstd`-compressed `.temu` byte blob.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let json = serde_json::to_vec(self).map_err(|e| format!("encode replay: {e}"))?;
        let compressed = zstd::bulk::compress(&json, 6).map_err(|e| format!("zstd replay: {e}"))?;
        let mut out = Vec::with_capacity(4 + compressed.len());
        out.extend_from_slice(REPLAY_MAGIC);
        out.extend_from_slice(&compressed);
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 5 || &bytes[..4] != REPLAY_MAGIC {
            return Err("Invalid .temu replay header".into());
        }
        let raw = zstd::bulk::decompress(&bytes[4..], 32 * 1024 * 1024)
            .map_err(|e| format!("decompress replay: {e}"))?;
        serde_json::from_slice(&raw).map_err(|e| format!("decode replay: {e}"))
    }

    pub fn duration_secs(&self) -> f32 {
        (self.total_frames as f64 / self.fps.max(1.0)) as f32
    }

    /// Expands RLE runs into per-frame `[PadState; 4]` vector for O(1) playback & scrubbing.
    pub fn expand_frames(&self) -> Vec<[PadState; 4]> {
        let mut out = Vec::with_capacity(self.total_frames as usize);
        for run in &self.runs {
            let frame = [
                PadState(run.pads[0]),
                PadState(run.pads[1]),
                PadState(run.pads[2]),
                PadState(run.pads[3]),
            ];
            for _ in 0..run.count {
                out.push(frame);
            }
        }
        out
    }
}

/// Records live frames into a compact RLE replay while playing solo or online.
pub struct ReplayRecorder {
    core_id: String,
    core_sha256: String,
    rom_title: String,
    rom_sha256: String,
    fps: f64,
    initial_state_zstd: Vec<u8>,
    runs: Vec<RleRun>,
    total_frames: u64,
}

impl ReplayRecorder {
    pub fn start<C: EmuCore>(core: &C) -> Self {
        let raw = core.serialize();
        let initial_state_zstd = zstd::bulk::compress(&raw, 3).unwrap_or(raw);
        Self {
            core_id: core.core_id().to_string(),
            core_sha256: core.core_sha256().to_string(),
            rom_title: core.rom_title().to_string(),
            rom_sha256: core.rom_sha256().to_string(),
            fps: core.fps(),
            initial_state_zstd,
            runs: Vec::new(),
            total_frames: 0,
        }
    }

    pub fn push_frame(&mut self, pads: &[PadState; 4]) {
        let raw = [pads[0].0, pads[1].0, pads[2].0, pads[3].0];
        if let Some(last) = self.runs.last_mut() {
            if last.pads == raw && last.count < u32::MAX {
                last.count += 1;
                self.total_frames += 1;
                return;
            }
        }
        self.runs.push(RleRun { count: 1, pads: raw });
        self.total_frames += 1;
    }

    pub fn total_frames(&self) -> u64 {
        self.total_frames
    }

    pub fn finish(self) -> ReplayFile {
        ReplayFile {
            core_id: self.core_id,
            core_sha256: self.core_sha256,
            rom_title: self.rom_title,
            rom_sha256: self.rom_sha256,
            fps: self.fps,
            total_frames: self.total_frames,
            initial_state_zstd: self.initial_state_zstd,
            runs: self.runs,
        }
    }
}

/// Deterministic local replay player with Play/Pause, 0.5x/1x/2x speed, and instant scrubbing!
pub struct ReplayPlayer {
    pub file: ReplayFile,
    frames: Vec<[PadState; 4]>,
    checkpoints: BTreeMap<u64, Vec<u8>>,
    pub cursor: u64,
    pub paused: bool,
    pub speed_x: f32,
    speed_accum: f32,
}

impl ReplayPlayer {
    pub fn load<C: EmuCore>(file: ReplayFile, core: &mut C) -> Result<Self, String> {
        let raw_init = zstd::bulk::decompress(&file.initial_state_zstd, 32 * 1024 * 1024)
            .unwrap_or_else(|_| file.initial_state_zstd.clone());
        if !core.unserialize(&raw_init) {
            return Err("Core failed to restore replay initial savestate".into());
        }
        let frames = file.expand_frames();
        let mut checkpoints = BTreeMap::new();
        checkpoints.insert(0, raw_init);
        Ok(Self {
            file,
            frames,
            checkpoints,
            cursor: 0,
            paused: false,
            speed_x: 1.0,
            speed_accum: 0.0,
        })
    }

    pub fn total_frames(&self) -> u64 {
        self.frames.len() as u64
    }

    /// Advances playback by 1 display tick (respecting `paused` and `speed_x`).
    pub fn tick<C: EmuCore>(&mut self, core: &mut C) {
        if self.paused || self.cursor >= self.total_frames() {
            return;
        }
        self.speed_accum += self.speed_x.clamp(0.25, 4.0);
        let steps = self.speed_accum.floor() as usize;
        self.speed_accum -= steps as f32;

        for s in 0..steps {
            if self.cursor >= self.total_frames() {
                break;
            }
            if self.cursor % CHECKPOINT_INTERVAL == 0 && !self.checkpoints.contains_key(&self.cursor)
            {
                self.checkpoints.insert(self.cursor, core.serialize());
            }
            let pads = self.frames[self.cursor as usize];
            let render = s + 1 == steps;
            core.step(&pads, render);
            self.cursor += 1;
        }
    }

    /// Instantly seeks forward or backward to `target_frame` using cached 5-second checkpoints.
    pub fn seek<C: EmuCore>(&mut self, target_frame: u64, core: &mut C) {
        let clamped = target_frame.min(self.total_frames());
        let (&cp_frame, cp_state) = self
            .checkpoints
            .range(..=clamped)
            .next_back()
            .unwrap_or((&0, &self.checkpoints[&0]));
        if !core.unserialize(cp_state) {
            return;
        }
        self.cursor = cp_frame;
        while self.cursor < clamped {
            if self.cursor % CHECKPOINT_INTERVAL == 0 && !self.checkpoints.contains_key(&self.cursor)
            {
                self.checkpoints.insert(self.cursor, core.serialize());
            }
            let pads = self.frames[self.cursor as usize];
            let render = self.cursor + 1 == clamped;
            core.step(&pads, render);
            self.cursor += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin_core::HyperPuckCore;

    #[test]
    fn tiny_replay_compresses_under_4kb_and_scrubs_bit_identically() {
        let mut live = HyperPuckCore::new();
        let mut rec = ReplayRecorder::start(&live);
        let mut up = PadState::default();
        up.set(PadState::UP, true);
        let mut down = PadState::default();
        down.set(PadState::DOWN, true);
        down.set(PadState::A, true);

        let mut expected_at_120 = Vec::new();
        for f in 0..360u64 {
            let mut pads = [PadState::default(); 4];
            pads[0] = if (f / 20) % 2 == 0 { up } else { down };
            pads[1] = if (f / 15) % 2 == 0 { down } else { up };
            rec.push_frame(&pads);
            live.step(&pads, false);
            if f + 1 == 120 {
                expected_at_120 = live.serialize();
            }
        }
        let expected_end = live.serialize();
        let replay = rec.finish();
        let blob = replay.to_bytes().unwrap();
        assert!(
            blob.len() < 4096,
            "6 seconds of 60fps 2P match should be <4 KB (got {} B)",
            blob.len()
        );

        let decoded = ReplayFile::from_bytes(&blob).unwrap();
        let mut pb_core = HyperPuckCore::new();
        let mut player = ReplayPlayer::load(decoded, &mut pb_core).unwrap();
        player.seek(360, &mut pb_core);
        assert_eq!(pb_core.serialize(), expected_end, "forward seek must match end state");

        // Scrub backward to frame 120 and verify bit-identical restoration!
        player.seek(120, &mut pb_core);
        assert_eq!(pb_core.serialize(), expected_at_120, "backward scrub must be bit-identical");
    }
}
