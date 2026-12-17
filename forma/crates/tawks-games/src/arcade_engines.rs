//! Exact 1:1 Rust game engines + True 3D Perspective Renderers (`arcade_3d.rs`) for all 6 Tawks Arcade games:
//! `Lantern`, `Skyline`, `Drift`, `Gale`, `Observatory`, `Foundry`.
//! Visual palettes, lighting, skies, cameras, and rules match `/apps/tawks/src/lib/games/*` on `tawks.app`.

use crate::arcade_3d::{hex_rgb, mix3, Camera3D, Scene3D, Vec3};
use forma_core::PointerEventKind;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone)]
pub struct ToolButton {
    pub id: String,
    pub label: String,
    pub active: bool,
}

pub enum ArcadeEngine {
    Lantern(LanternState),
    Skyline(SkylineState),
    Drift(DriftState),
    Gale(GaleState),
    Observatory(ObservatoryState),
    Foundry(FoundryState),
    Empty(String),
}

/// Parse `"YYYY-MM-DD"` into day of week (`0 = Sunday, 1 = Monday, ..., 6 = Saturday`).
fn day_of_week(day: &str) -> usize {
    let mut parts = day.split('-');
    let y: i32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(2026);
    let m: i32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(11);
    let d: i32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(23);
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let yy = if m < 3 { y - 1 } else { y };
    let idx = (yy + yy / 4 - yy / 100 + yy / 400 + T[(m - 1).clamp(0, 11) as usize] + d)
        .rem_euclid(7);
    idx as usize
}

#[derive(Debug, Clone)]
pub struct DriftHudInfo {
    pub day_name: String,
    pub subtitle: String,
    pub timer: String,
    pub rings: String,
    pub speed: String,
    pub is_idle: bool,
    pub is_finished: bool,
}

impl ArcadeEngine {
    pub fn drift_hud(&self, day: &str) -> Option<DriftHudInfo> {
        let Self::Drift(s) = self else { return None; };
        let dow = day_of_week(day);
        let day_name = match dow {
            0 => "Sunday",
            1 => "Monday",
            2 => "Tuesday",
            3 => "Wednesday",
            4 => "Thursday",
            5 => "Friday",
            _ => "Saturday",
        };
        let diff = match s.course.level {
            1 => "Gentle",
            2 => "Easy",
            3 => "Steady",
            4 => "Tricky",
            _ => "Hard",
        };
        let look = forma_bevy::drift::look_for(s.course.look.unwrap_or(3));
        let secs = s.flight.tick / 60;
        let mins = secs / 60;
        let rem = secs % 60;
        let kmh = if s.running { (s.flight.v * 3.6).round() as i32 } else { 0 };
        Some(DriftHudInfo {
            day_name: day_name.to_string(),
            subtitle: format!("{diff}, {}", look.name),
            timer: format!("{mins}:{rem:02}"),
            rings: format!("{} / {}", s.flight.rings, s.course.rings.len()),
            speed: format!("{kmh} km/h"),
            is_idle: !s.running && !s.flight.finished,
            is_finished: s.flight.finished,
        })
    }

    pub fn from_puzzle(game: &str, puzzle: &Value, day: &str) -> Self {
        let dow = day_of_week(day);
        match game {
            "lantern" => match serde_json::from_value::<LanternPuzzle>(puzzle.clone()) {
                Ok(p) => Self::Lantern(LanternState::new(p)),
                Err(e) => Self::Empty(format!("Lantern parse error: {e}")),
            },
            "skyline" => match serde_json::from_value::<SkylinePuzzle>(puzzle.clone()) {
                Ok(p) => Self::Skyline(SkylineState::new(p)),
                Err(e) => Self::Empty(format!("Skyline parse error: {e}")),
            },
            "drift" => match serde_json::from_value::<DriftCourse>(puzzle.clone()) {
                Ok(mut c) => {
                    if c.look.is_none() {
                        c.look = Some(((dow + 2) % 4) as u32);
                    }
                    Self::Drift(DriftState::new(c))
                }
                Err(e) => Self::Empty(format!("Drift parse error: {e}")),
            },
            "gale" => match serde_json::from_value::<GaleCourse>(puzzle.clone()) {
                Ok(mut c) => {
                    // `gale/look.ts` always selects weather by day-of-week (`Date.getUTCDay()`: Mon=1 Clear morning)
                    c.look = dow as u32;
                    Self::Gale(GaleState::new(c))
                }
                Err(e) => Self::Empty(format!("Gale parse error: {e}")),
            },
            "observatory" => match serde_json::from_value::<ObsPuzzle>(puzzle.clone()) {
                Ok(p) => Self::Observatory(ObservatoryState::new(p)),
                Err(e) => Self::Empty(format!("Observatory parse error: {e}")),
            },
            "foundry" => match serde_json::from_value::<FoundryPuzzle>(puzzle.clone()) {
                Ok(p) => Self::Foundry(FoundryState::new(p)),
                Err(e) => Self::Empty(format!("Foundry parse error: {e}")),
            },
            other => Self::Empty(format!("Unknown arcade game: {other}")),
        }
    }

    pub fn render(&self, cw: u32, ch: u32) -> Vec<u8> {
        match self {
            Self::Lantern(s) => s.render(cw, ch),
            Self::Skyline(s) => s.render(cw, ch),
            Self::Drift(s) => s.render(cw, ch),
            Self::Gale(s) => s.render(cw, ch),
            Self::Observatory(s) => s.render(cw, ch),
            Self::Foundry(s) => s.render(cw, ch),
            Self::Empty(msg) => {
                let mut sc = Scene3D::new(cw, ch);
                sc.fill_sky([0.05, 0.06, 0.09], [0.06, 0.07, 0.11], [0.08, 0.09, 0.13], [0.04, 0.05, 0.08], 0.5);
                sc.text_2d(24, ch as i32 / 2 - 4, msg, 1, [180, 180, 195, 255]);
                sc.px
            }
        }
    }

    pub fn on_pointer(&mut self, kind: PointerEventKind, x: f32, y: f32, cw: u32, ch: u32) -> bool {
        match self {
            Self::Lantern(s) => s.on_pointer(kind, x, y, cw, ch),
            Self::Skyline(s) => s.on_pointer(kind, x, y, cw, ch),
            Self::Drift(s) => s.on_pointer(kind),
            Self::Gale(s) => s.on_pointer(kind, x, cw),
            Self::Observatory(s) => s.on_pointer(kind, x, y, cw, ch),
            Self::Foundry(s) => s.on_pointer(kind, x, y, cw, ch),
            Self::Empty(_) => false,
        }
    }

    pub fn on_key(&mut self, key: &str) -> bool {
        match self {
            Self::Lantern(s) => s.on_key(key),
            Self::Skyline(s) => s.on_key(key),
            Self::Drift(s) => s.on_key(key),
            Self::Gale(s) => s.on_key(key),
            Self::Observatory(s) => s.on_key(key),
            Self::Foundry(s) => s.on_key(key),
            Self::Empty(_) => false,
        }
    }

    pub fn on_tool(&mut self, id: &str) -> bool {
        match self {
            Self::Lantern(s) => s.on_tool(id),
            Self::Skyline(s) => s.on_tool(id),
            Self::Drift(s) => s.on_tool(id),
            Self::Gale(s) => s.on_tool(id),
            Self::Observatory(s) => s.on_tool(id),
            Self::Foundry(s) => s.on_tool(id),
            Self::Empty(_) => false,
        }
    }

    pub fn is_realtime_running(&self) -> bool {
        match self {
            Self::Drift(s) => s.running && !s.flight.finished,
            Self::Gale(s) => s.running && !s.boat.finished,
            Self::Foundry(s) => s.running && s.sim.as_ref().is_some_and(|sim| !sim.done()),
            _ => false,
        }
    }

    pub fn tick_frame(&mut self) -> bool {
        match self {
            Self::Drift(s) => s.tick_frame(),
            Self::Gale(s) => s.tick_frame(),
            Self::Foundry(s) => s.tick_frame(),
            _ => false,
        }
    }

    pub fn tools(&self) -> Vec<ToolButton> {
        match self {
            Self::Lantern(s) => s.tools(),
            Self::Skyline(s) => s.tools(),
            Self::Drift(s) => s.tools(),
            Self::Gale(s) => s.tools(),
            Self::Observatory(s) => s.tools(),
            Self::Foundry(s) => s.tools(),
            Self::Empty(_) => Vec::new(),
        }
    }

    pub fn status_line(&self) -> String {
        match self {
            Self::Lantern(s) => s.status_line(),
            Self::Skyline(s) => s.status_line(),
            Self::Drift(s) => s.status_line(),
            Self::Gale(s) => s.status_line(),
            Self::Observatory(s) => s.status_line(),
            Self::Foundry(s) => s.status_line(),
            Self::Empty(m) => m.clone(),
        }
    }

    pub fn is_solved(&self) -> bool {
        match self {
            Self::Lantern(s) => s.is_solved(),
            Self::Skyline(s) => s.is_solved(),
            Self::Drift(s) => s.flight.finished,
            Self::Gale(s) => s.boat.finished,
            Self::Observatory(s) => s.night.done(),
            Self::Foundry(s) => s.shipped_cycles.is_some(),
            Self::Empty(_) => false,
        }
    }

    pub fn build_play_json(&self) -> Option<Value> {
        match self {
            Self::Lantern(s) => s.build_play_json(),
            Self::Skyline(s) => s.build_play_json(),
            Self::Drift(s) => s.build_play_json(),
            Self::Gale(s) => s.build_play_json(),
            Self::Observatory(s) => s.build_play_json(),
            Self::Foundry(s) => s.build_play_json(),
            Self::Empty(_) => None,
        }
    }
}

// ============================================================================
// 1. LANTERN — Moonlit 3D Courtyard Optical Diorama (`lantern/scene.ts`)
// ============================================================================

const L_RED: u8 = 1;
const L_GREEN: u8 = 2;
const L_BLUE: u8 = 4;
const L_BITS: [u8; 3] = [L_RED, L_GREEN, L_BLUE];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanternKind {
    Mirror,
    Splitter,
    Prism,
}

impl LanternKind {
    fn period(self) -> u8 {
        match self {
            Self::Splitter => 2,
            Self::Mirror | Self::Prism => 4,
        }
    }
    fn bend(self, turn: u8, dir: u8, bit: u8) -> [Option<u8>; 2] {
        match self {
            Self::Mirror => {
                let t = turn % 4;
                if dir == (t + 2) % 4 {
                    [Some((t + 1) % 4), None]
                } else if dir == (t + 3) % 4 {
                    [Some(t), None]
                } else {
                    [None, None]
                }
            }
            Self::Splitter => {
                let reflected = if turn % 2 == 0 { dir ^ 1 } else { 3 - dir };
                [Some(dir), Some(reflected)]
            }
            Self::Prism => {
                if dir != turn % 4 {
                    return [None, None];
                }
                let out = match bit {
                    L_RED => (dir + 3) % 4,
                    L_GREEN => dir,
                    _ => (dir + 1) % 4,
                };
                [Some(out), None]
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct LanternSrc {
    pub x: i8,
    pub z: i8,
    pub dir: u8,
    pub color: u8,
}
#[derive(Debug, Clone, Deserialize)]
pub struct LanternCrystal {
    pub x: i8,
    pub z: i8,
    pub color: u8,
}
#[derive(Debug, Clone, Deserialize)]
pub struct LanternRock {
    pub x: i8,
    pub z: i8,
}
#[derive(Debug, Clone, Deserialize)]
pub struct LanternPiece {
    pub kind: LanternKind,
    pub x: i8,
    pub z: i8,
    pub turn: u8,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct LanternPuzzle {
    pub size: i8,
    pub level: u8,
    pub lanterns: Vec<LanternSrc>,
    pub crystals: Vec<LanternCrystal>,
    pub rocks: Vec<LanternRock>,
    pub pieces: Vec<LanternPiece>,
    pub par_moves: i32,
    pub par_seconds: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "a", rename_all = "snake_case")]
pub enum LanternAction {
    Turn { p: usize, by: i8 },
    Undo,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LCell {
    Empty,
    Lantern,
    Crystal(usize),
    Rock,
    Piece(usize),
}

pub struct LanternState {
    pub puzzle: LanternPuzzle,
    cells: Vec<LCell>,
    turns: Vec<u8>,
    history: Vec<(usize, i8)>,
    moves: Vec<LanternAction>,
    received: Vec<u8>,
    edges: Vec<[i8; 4]>,
    hover_cell: Option<(i8, i8)>,
    cam_yaw: f32,
    cam_pitch: f32,
    drag_start: Option<(f32, f32)>,
    drag_last: Option<(f32, f32)>,
    dragging_cam: bool,
    started_at: std::time::Instant,
}

fn lantern_rgb(bits: u8) -> [f32; 3] {
    match bits & 7 {
        1 => hex_rgb("#ff3b4e"),
        2 => hex_rgb("#3dff6e"),
        3 => hex_rgb("#ffd83a"),
        4 => hex_rgb("#3b7bff"),
        5 => hex_rgb("#c04dff"),
        6 => hex_rgb("#2ef0ff"),
        7 => hex_rgb("#fff1d0"),
        _ => [0.35, 0.37, 0.44],
    }
}

fn lantern_step(x: i8, z: i8, dir: u8) -> (i8, i8) {
    match dir % 4 {
        0 => (x, z - 1),
        1 => (x + 1, z),
        2 => (x, z + 1),
        _ => (x - 1, z),
    }
}

impl LanternState {
    pub fn new(puzzle: LanternPuzzle) -> Self {
        let n = puzzle.size as usize;
        let mut cells = vec![LCell::Empty; n * n];
        let at = |x: i8, z: i8| z as usize * n + x as usize;
        for l in &puzzle.lanterns {
            cells[at(l.x, l.z)] = LCell::Lantern;
        }
        for r in &puzzle.rocks {
            cells[at(r.x, r.z)] = LCell::Rock;
        }
        for (i, c) in puzzle.crystals.iter().enumerate() {
            cells[at(c.x, c.z)] = LCell::Crystal(i);
        }
        for (i, p) in puzzle.pieces.iter().enumerate() {
            cells[at(p.x, p.z)] = LCell::Piece(i);
        }
        let turns = puzzle
            .pieces
            .iter()
            .map(|p| p.turn % p.kind.period())
            .collect();
        let mut s = Self {
            puzzle,
            cells,
            turns,
            history: Vec::new(),
            moves: Vec::new(),
            received: Vec::new(),
            edges: Vec::new(),
            hover_cell: None,
            cam_yaw: 0.58,
            cam_pitch: 0.72,
            drag_start: None,
            drag_last: None,
            dragging_cam: false,
            started_at: std::time::Instant::now(),
        };
        s.retrace();
        s
    }

    fn camera(&self, cw: u32, ch: u32) -> Camera3D {
        let n = self.puzzle.size.max(3) as f32;
        let radius = n * 1.98;
        let horiz = radius * self.cam_pitch.cos();
        let elev = (radius * self.cam_pitch.sin()).max(1.8);
        let pos = Vec3::new(self.cam_yaw.sin() * horiz, elev, self.cam_yaw.cos() * horiz);
        Camera3D::look_at(pos, Vec3::new(0.0, 0.05, 0.0), Vec3::new(0.0, 1.0, 0.0), 36.0, cw, ch)
    }

    fn tile_world(&self, gx: i8, gz: i8, y: f32) -> Vec3 {
        let half = (self.puzzle.size as f32 - 1.0) * 0.5;
        Vec3::new(gx as f32 - half, y, gz as f32 - half)
    }

    fn pick_cell(&self, sx: f32, sy: f32, cw: u32, ch: u32) -> Option<(i8, i8)> {
        let cam = self.camera(cw, ch);
        let hit = cam.ray_plane_y(sx, sy, cw as f32, ch as f32, 0.2)?;
        let half = (self.puzzle.size as f32 - 1.0) * 0.5;
        let gx = (hit.x + half).round() as i8;
        let gz = (hit.z + half).round() as i8;
        if gx >= 0 && gz >= 0 && gx < self.puzzle.size && gz < self.puzzle.size {
            Some((gx, gz))
        } else {
            None
        }
    }

    fn retrace(&mut self) {
        let n = self.puzzle.size;
        let mut received = vec![0u8; self.puzzle.crystals.len()];
        let mut edges: BTreeMap<(i8, i8, u8), u8> = BTreeMap::new();
        let mut seen = vec![0u8; n as usize * n as usize * 4];
        let mut beams: Vec<(i8, i8, u8, u8)> = Vec::new();
        for l in &self.puzzle.lanterns {
            for bit in L_BITS {
                if l.color & bit != 0 {
                    beams.push((l.x, l.z, l.dir % 4, bit));
                }
            }
        }
        while let Some((x, z, dir, bit)) = beams.pop() {
            let slot = (z as usize * n as usize + x as usize) * 4 + dir as usize;
            if seen[slot] & bit != 0 {
                continue;
            }
            seen[slot] |= bit;
            *edges.entry((x, z, dir)).or_default() |= bit;
            let (nx, nz) = lantern_step(x, z, dir);
            if nx < 0 || nz < 0 || nx >= n || nz >= n {
                continue;
            }
            match self.cells[nz as usize * n as usize + nx as usize] {
                LCell::Empty => beams.push((nx, nz, dir, bit)),
                LCell::Crystal(c) => received[c] |= bit,
                LCell::Lantern | LCell::Rock => {}
                LCell::Piece(p) => {
                    for out in self.puzzle.pieces[p]
                        .kind
                        .bend(self.turns[p], dir, bit)
                        .into_iter()
                        .flatten()
                    {
                        beams.push((nx, nz, out, bit));
                    }
                }
            }
        }
        self.received = received;
        self.edges = edges
            .into_iter()
            .map(|((x, z, dir), bits)| [x, z, dir as i8, bits as i8])
            .collect();
    }

    fn turn_piece(&mut self, p: usize, by: i8) {
        if p >= self.turns.len() {
            return;
        }
        let period = self.puzzle.pieces[p].kind.period() as i8;
        self.turns[p] = (self.turns[p] as i8 + by).rem_euclid(period) as u8;
        self.history.push((p, by));
        self.moves.push(LanternAction::Turn { p, by });
        self.retrace();
    }

    fn undo(&mut self) -> bool {
        if let Some((p, by)) = self.history.pop() {
            let period = self.puzzle.pieces[p].kind.period() as i8;
            self.turns[p] = (self.turns[p] as i8 - by).rem_euclid(period) as u8;
            self.moves.push(LanternAction::Undo);
            self.retrace();
            true
        } else {
            false
        }
    }

    fn reset(&mut self) {
        self.turns = self
            .puzzle
            .pieces
            .iter()
            .map(|p| p.turn % p.kind.period())
            .collect();
        self.history.clear();
        self.moves.clear();
        self.started_at = std::time::Instant::now();
        self.retrace();
    }

    pub fn on_pointer(&mut self, kind: PointerEventKind, x: f32, y: f32, cw: u32, ch: u32) -> bool {
        match kind {
            PointerEventKind::Down => {
                self.drag_start = Some((x, y));
                self.drag_last = Some((x, y));
                self.dragging_cam = false;
                false
            }
            PointerEventKind::Move => {
                if let (Some((sx, sy)), Some((lx, ly))) = (self.drag_start, self.drag_last) {
                    let moved = (x - sx).hypot(y - sy);
                    if moved > 6.0 {
                        self.dragging_cam = true;
                    }
                    if self.dragging_cam {
                        let dx = x - lx;
                        let dy = y - ly;
                        self.cam_yaw -= dx * 0.010;
                        self.cam_pitch = (self.cam_pitch + dy * 0.008).clamp(0.28, 1.38);
                        self.drag_last = Some((x, y));
                        return true;
                    }
                    self.drag_last = Some((x, y));
                    return false;
                }
                let cell = self.pick_cell(x, y, cw, ch);
                if self.hover_cell != cell {
                    self.hover_cell = cell;
                    return true;
                }
                false
            }
            PointerEventKind::Up => {
                let was_drag = self.dragging_cam;
                self.drag_start = None;
                self.drag_last = None;
                self.dragging_cam = false;
                if was_drag {
                    return false;
                }
                if let Some((gx, gz)) = self.pick_cell(x, y, cw, ch) {
                    if let LCell::Piece(p) =
                        self.cells[gz as usize * self.puzzle.size as usize + gx as usize]
                    {
                        self.turn_piece(p, 1);
                        return true;
                    }
                }
                false
            }
        }
    }

    pub fn on_key(&mut self, key: &str) -> bool {
        match key {
            "u" | "backspace" => self.undo(),
            "r" => {
                self.reset();
                true
            }
            "left" | "a" => {
                self.cam_yaw -= 0.25;
                true
            }
            "right" | "d" => {
                self.cam_yaw += 0.25;
                true
            }
            _ => false,
        }
    }

    pub fn on_tool(&mut self, id: &str) -> bool {
        match id {
            "undo" => self.undo(),
            "reset" => {
                self.reset();
                true
            }
            "rot_l" => {
                self.cam_yaw -= 0.35;
                true
            }
            "rot_r" => {
                self.cam_yaw += 0.35;
                true
            }
            _ => false,
        }
    }

    pub fn tools(&self) -> Vec<ToolButton> {
        vec![
            ToolButton { id: "undo".into(), label: "Undo (U)".into(), active: false },
            ToolButton { id: "reset".into(), label: "Reset (R)".into(), active: false },
            ToolButton { id: "rot_l".into(), label: "⟲ Orbit".into(), active: false },
            ToolButton { id: "rot_r".into(), label: "Orbit ⟳".into(), active: false },
        ]
    }

    pub fn is_solved(&self) -> bool {
        !self.puzzle.crystals.is_empty()
            && self
                .puzzle
                .crystals
                .iter()
                .zip(&self.received)
                .all(|(c, &g)| c.color == g)
    }

    pub fn status_line(&self) -> String {
        let lit = self
            .puzzle
            .crystals
            .iter()
            .zip(&self.received)
            .filter(|(c, &g)| c.color == g)
            .count();
        let total = self.puzzle.crystals.len();
        let moves = self
            .moves
            .iter()
            .filter(|a| matches!(a, LanternAction::Turn { .. }))
            .count();
        if self.is_solved() {
            format!(
                "SOLVED! {lit}/{total} crystals matched in {moves} turns (par {}) — click Submit Play!",
                self.puzzle.par_moves
            )
        } else {
            format!(
                "Click mirrors, splitters & prisms in the courtyard to rotate · Crystals {lit}/{total} · Turns {moves}/{}",
                self.puzzle.par_moves
            )
        }
    }

    pub fn build_play_json(&self) -> Option<Value> {
        if !self.is_solved() {
            return None;
        }
        let elapsed_ms = self.started_at.elapsed().as_millis().max(1500) as i64;
        Some(json!({ "moves": self.moves, "elapsed_ms": elapsed_ms }))
    }

    pub fn render(&self, cw: u32, ch: u32) -> Vec<u8> {
        let mut sc = Scene3D::new(cw, ch);
        // Moonlit indigo night sky + dark garden water
        sc.fill_sky(
            hex_rgb("#070b1a"),
            hex_rgb("#111936"),
            hex_rgb("#1d2b4e"),
            hex_rgb("#080d1a"),
            0.34,
        );
        sc.sun_dir = Vec3::new(-0.4, 0.82, 0.4).norm();
        sc.sun_color = hex_rgb("#9bb7ff");
        sc.hemi_sky = hex_rgb("#48629c");
        sc.hemi_ground = hex_rgb("#171c2b");
        sc.fog_color = hex_rgb("#0e1529");
        sc.fog_near = 14.0;
        sc.fog_far = 36.0;

        let cam = self.camera(cw, ch);
        let sz = self.puzzle.size;
        let span = sz as f32 * 0.5 + 0.55;

        // Surrounding dark moonlit forest pond + stylized pine silhouettes + stone courtyard plinth
        sc.quad_lit(
            &cam,
            Vec3::new(-18.0, -0.45, -18.0),
            Vec3::new(18.0, -0.45, -18.0),
            Vec3::new(18.0, -0.45, 18.0),
            Vec3::new(-18.0, -0.45, 18.0),
            hex_rgb("#071522"),
            1.0,
            false,
        );
        // Dark moonlit evergreen pines encircling the pond (matching lantern/scene.ts)
        for &(tx, tz, th) in &[
            (-span - 1.3, -span - 0.8, 2.2),
            (-span - 0.4, -span - 1.6, 2.6),
            (span + 0.9, -span - 1.3, 2.4),
            (span + 1.5, -0.2, 2.0),
            (-span - 1.6, 0.6, 2.3),
            (-span - 0.8, span + 1.4, 1.8),
            (span + 1.1, span + 1.1, 1.9),
        ] {
            sc.cylinder_lit(&cam, Vec3::new(tx, -0.45, tz), 0.14, 0.55, 6, hex_rgb("#1c1917"), hex_rgb("#26211e"));
            sc.octahedron_lit(&cam, Vec3::new(tx, 0.65, tz), 0.68, th * 0.55, 0.68, hex_rgb("#0c1c1e"), false);
            sc.octahedron_lit(&cam, Vec3::new(tx, 1.25, tz), 0.48, th * 0.42, 0.48, hex_rgb("#102629"), false);
        }
        sc.box_lit(
            &cam,
            Vec3::new(0.0, -0.22, 0.0),
            Vec3::new(span, 0.22, span),
            hex_rgb("#18223d"),
            hex_rgb("#212f54"),
            1.0,
        );

        // Individual carved deep-indigo stone courtyard tiles
        for gz in 0..sz {
            for gx in 0..sz {
                let c = self.tile_world(gx, gz, 0.02);
                let is_hov = self.hover_cell == Some((gx, gz));
                let is_piece = matches!(self.cells[gz as usize * sz as usize + gx as usize], LCell::Piece(_));
                let top = if is_hov && is_piece {
                    hex_rgb("#475a8a")
                } else if (gx + gz) % 2 == 0 {
                    hex_rgb("#223052")
                } else {
                    hex_rgb("#1c2846")
                };
                sc.box_lit(&cam, c, Vec3::new(0.45, 0.04, 0.45), hex_rgb("#11192e"), top, 1.0);
            }
        }

        // Mossy courtyard boulders (rocks)
        for r in &self.puzzle.rocks {
            let c = self.tile_world(r.x, r.z, 0.34);
            sc.box_lit(&cam, c, Vec3::new(0.36, 0.28, 0.36), hex_rgb("#3f4554"), hex_rgb("#566070"), 1.0);
            sc.box_lit(
                &cam,
                Vec3::new(c.x - 0.1, c.y + 0.16, c.z - 0.08),
                Vec3::new(0.24, 0.16, 0.22),
                hex_rgb("#485060"),
                hex_rgb("#4e6958"),
                1.0,
            );
        }

        // Brass Lanterns
        for l in &self.puzzle.lanterns {
            let base = self.tile_world(l.x, l.z, 0.06);
            let col = lantern_rgb(l.color);
            sc.cylinder_lit(&cam, base, 0.26, 0.24, 8, hex_rgb("#5e472b"), hex_rgb("#8c6b3d"));
            sc.cylinder_lit(&cam, Vec3::new(base.x, base.y + 0.24, base.z), 0.20, 0.36, 8, col, col);
            sc.cylinder_lit(&cam, Vec3::new(base.x, base.y + 0.60, base.z), 0.28, 0.10, 8, hex_rgb("#6e5332"), hex_rgb("#9e7a48"));
            sc.glow_3d(&cam, Vec3::new(base.x, 0.46, base.z), 0.9, col, 0.65);
        }

        // 3D Rotatable Pieces (Mirrors / Splitters / Prisms)
        for (i, p) in self.puzzle.pieces.iter().enumerate() {
            let base = self.tile_world(p.x, p.z, 0.06);
            let t = self.turns[i];
            let is_hov = self.hover_cell == Some((p.x, p.z));
            sc.cylinder_lit(
                &cam,
                base,
                0.28,
                0.10,
                8,
                hex_rgb("#3c4356"),
                if is_hov { hex_rgb("#ffd27a") } else { hex_rgb("#5a647e") },
            );
            let cy = 0.46;
            match p.kind {
                LanternKind::Mirror => {
                    // Angled 3D silvered mirror frame
                    let (dx, dz, nx, nz) = match t % 4 {
                        0 => (0.34, 0.34, 0.06, -0.06),
                        1 => (-0.34, 0.34, 0.06, 0.06),
                        2 => (-0.34, -0.34, -0.06, 0.06),
                        _ => (0.34, -0.34, -0.06, -0.06),
                    };
                    let p0 = Vec3::new(base.x - dx, 0.16, base.z - dz);
                    let p1 = Vec3::new(base.x + dx, 0.16, base.z + dz);
                    let p2 = Vec3::new(base.x + dx, 0.76, base.z + dz);
                    let p3 = Vec3::new(base.x - dx, 0.76, base.z - dz);
                    // Dark slate backing
                    sc.quad_lit(
                        &cam,
                        Vec3::new(p0.x - nx, p0.y, p0.z - nz),
                        Vec3::new(p1.x - nx, p1.y, p1.z - nz),
                        Vec3::new(p2.x - nx, p2.y, p2.z - nz),
                        Vec3::new(p3.x - nx, p3.y, p3.z - nz),
                        hex_rgb("#434b5e"),
                        1.0,
                        false,
                    );
                    // Reflective silver front face
                    sc.quad_lit(
                        &cam,
                        Vec3::new(p0.x + nx, p0.y, p0.z + nz),
                        Vec3::new(p1.x + nx, p1.y, p1.z + nz),
                        Vec3::new(p2.x + nx, p2.y, p2.z + nz),
                        Vec3::new(p3.x + nx, p3.y, p3.z + nz),
                        hex_rgb("#a8e4ff"),
                        1.0,
                        true,
                    );
                }
                LanternKind::Splitter => {
                    let (dx, dz) = if t % 2 == 0 { (0.34, 0.34) } else { (-0.34, 0.34) };
                    sc.quad_lit(
                        &cam,
                        Vec3::new(base.x - dx, 0.16, base.z - dz),
                        Vec3::new(base.x + dx, 0.16, base.z + dz),
                        Vec3::new(base.x + dx, 0.76, base.z + dz),
                        Vec3::new(base.x - dx, 0.76, base.z - dz),
                        hex_rgb("#c084fc"),
                        0.72,
                        true,
                    );
                    sc.glow_3d(&cam, Vec3::new(base.x, cy, base.z), 0.55, hex_rgb("#c04dff"), 0.35);
                }
                LanternKind::Prism => {
                    let (fx, fz) = match t % 4 {
                        0 => (0.0, -0.34),
                        1 => (0.34, 0.0),
                        2 => (0.0, 0.34),
                        _ => (-0.34, 0.0),
                    };
                    let (rx, rz) = (-fz, fx);
                    let a = Vec3::new(base.x + fx, 0.46, base.z + fz);
                    let b = Vec3::new(base.x - fx * 0.7 - rx * 0.85, 0.46, base.z - fz * 0.7 - rz * 0.85);
                    let c = Vec3::new(base.x - fx * 0.7 + rx * 0.85, 0.46, base.z - fz * 0.7 + rz * 0.85);
                    sc.tri_lit(&cam, a, b, c, hex_rgb("#e0f2fe"), 0.85, true);
                    sc.octahedron_lit(&cam, Vec3::new(base.x, 0.48, base.z), 0.24, 0.32, 0.24, hex_rgb("#bae6fd"), true);
                }
            }
        }

        // Faceted 3D Crystals
        for (i, c) in self.puzzle.crystals.iter().enumerate() {
            let pos = self.tile_world(c.x, c.z, 0.48);
            let want = lantern_rgb(c.color);
            let got = self.received.get(i).copied().unwrap_or(0);
            let matched = got == c.color;
            sc.cylinder_lit(&cam, self.tile_world(c.x, c.z, 0.06), 0.26, 0.12, 8, hex_rgb("#2e3345"), want);
            sc.octahedron_lit(
                &cam,
                pos,
                0.24,
                0.42,
                0.24,
                if matched { want } else { mix3(want, [0.12, 0.14, 0.2], 0.65) },
                matched,
            );
            sc.glow_3d(&cam, pos, if matched { 1.35 } else { 0.55 }, want, if matched { 0.9 } else { 0.32 });
        }

        // Refined Volumetric Light Beams (crisp warm core + subtle halo matching lantern/scene.ts!)
        for &[x, z, dir, bits] in &self.edges {
            let col = lantern_rgb(bits as u8);
            let a = self.tile_world(x, z, 0.46);
            let (nx, nz) = lantern_step(x, z, dir as u8);
            let b = if nx < 0 || nz < 0 || nx >= sz || nz >= sz {
                let (dx, dz) = (nx as f32 - x as f32, nz as f32 - z as f32);
                Vec3::new(a.x + dx * 0.65, 0.46, a.z + dz * 0.65)
            } else {
                self.tile_world(nx, nz, 0.46)
            };
            let mid_floor = Vec3::new((a.x + b.x) * 0.5, 0.08, (a.z + b.z) * 0.5);
            sc.glow_3d(&cam, mid_floor, 0.65, col, 0.16);
            sc.beam_3d(&cam, a, b, 6.0, col, true, 0.28);
            sc.beam_3d(&cam, a, b, 2.2, col, true, 0.78);
            sc.beam_3d(&cam, a, b, 1.0, [1.0, 0.98, 0.90], true, 0.65);
        }

        // Soft floating garden fireflies over the dark pond
        for &(fx, fy, fz) in &[
            (-span - 0.6, 0.9, -1.2),
            (span + 0.8, 0.7, 0.5),
            (-1.2, 1.2, span + 0.9),
            (1.6, 0.8, -span - 0.5),
            (span + 0.4, 1.4, -1.6),
            (-span - 0.9, 0.6, 1.8),
        ] {
            sc.glow_3d(&cam, Vec3::new(fx, fy, fz), 0.22, hex_rgb("#d9f99d"), 0.85);
        }

        // Top-left HUD badge matching lantern.svelte
        let lit = self.puzzle.crystals.iter().enumerate().filter(|(i, c)| self.received.get(*i).copied().unwrap_or(0) == c.color).count();
        let tot = self.puzzle.crystals.len();
        sc.rect_2d(12, 10, 170, 44, [10, 14, 24, 185]);
        sc.rect_outline_2d(12, 10, 170, 44, 1, [255, 255, 255, 34]);
        sc.text_2d(20, 18, "LANTERN  GENTLE", 1, [235, 240, 250, 245]);
        sc.text_2d(20, 34, &format!("CRYSTALS {lit}/{tot}  PAR {}", self.puzzle.par_moves), 1, [160, 185, 220, 230]);

        sc.px
    }
}

// ============================================================================
// 2. SKYLINE — Golden-Hour 3D Sunlit Island (`skyline/scene.ts` + `board.ts`)
// ============================================================================

type Voxel = [i8; 3];

#[derive(Debug, Clone, Deserialize)]
pub struct SkylinePiece {
    pub name: String,
    pub voxels: Vec<Voxel>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct SkylinePuzzle {
    pub size: i8,
    pub height: i8,
    pub level: u8,
    pub pieces: Vec<SkylinePiece>,
    pub front: Vec<Vec<u8>>,
    pub side: Vec<Vec<u8>>,
    pub par_moves: i32,
    pub par_seconds: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SkyPlacement {
    x: i8,
    z: i8,
    r: u8,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "a", rename_all = "snake_case")]
pub enum SkyAction {
    Place { p: usize, x: i8, z: i8, r: u8 },
    Move { p: usize, x: i8, z: i8 },
    Rotate { p: usize },
    Remove { p: usize },
    Undo,
}

#[derive(Clone)]
struct SkyBoardState {
    placed: Vec<Option<SkyPlacement>>,
    order: Vec<usize>,
}

fn sky_rotate(voxels: &[Voxel], r: u8) -> Vec<Voxel> {
    let mut out = voxels.to_vec();
    for _ in 0..(r % 4) {
        for v in out.iter_mut() {
            *v = [-v[2], v[1], v[0]];
        }
    }
    let min_x = out.iter().map(|v| v[0]).min().unwrap_or(0);
    let min_z = out.iter().map(|v| v[2]).min().unwrap_or(0);
    for v in out.iter_mut() {
        v[0] -= min_x;
        v[2] -= min_z;
    }
    out.sort();
    out
}

fn sky_extent(voxels: &[Voxel]) -> (i8, i8, i8) {
    let w = voxels.iter().map(|v| v[0]).max().unwrap_or(0) + 1;
    let ht = voxels.iter().map(|v| v[1]).max().unwrap_or(0) + 1;
    let d = voxels.iter().map(|v| v[2]).max().unwrap_or(0) + 1;
    (w, ht, d)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SkyView {
    Home,
    Front,
    Side,
}

const SKY_FACADES: &[&str] = &[
    "#e07a5f", "#f2cc8f", "#81b29a", "#6d9dc5", "#d4a5c9", "#f4a261", "#a594c9", "#e9d8a6",
];

pub struct SkylineState {
    pub puzzle: SkylinePuzzle,
    state: SkyBoardState,
    history: Vec<SkyBoardState>,
    moves: Vec<SkyAction>,
    selected: usize,
    preview_rot: u8,
    hover_cell: Option<(i8, i8)>,
    view: SkyView,
    cam_yaw: f32,
    cam_pitch: f32,
    drag_start: Option<(f32, f32)>,
    drag_last: Option<(f32, f32)>,
    dragging_cam: bool,
    last_err: String,
    started_at: std::time::Instant,
}

impl SkylineState {
    pub fn new(puzzle: SkylinePuzzle) -> Self {
        let count = puzzle.pieces.len();
        Self {
            puzzle,
            state: SkyBoardState {
                placed: vec![None; count],
                order: Vec::new(),
            },
            history: Vec::new(),
            moves: Vec::new(),
            selected: 0,
            preview_rot: 0,
            hover_cell: None,
            view: SkyView::Home,
            cam_yaw: 0.77,
            cam_pitch: 0.38,
            drag_start: None,
            drag_last: None,
            dragging_cam: false,
            last_err: String::new(),
            started_at: std::time::Instant::now(),
        }
    }

    fn camera(&self, cw: u32, ch: u32) -> Camera3D {
        let n = self.puzzle.size.max(3) as f32;
        let h = self.puzzle.height.max(2) as f32;
        let target = Vec3::new(0.0, h * 0.42, 0.0);
        let dist = n * 2.02;
        let (pos, fov) = match self.view {
            SkyView::Home => {
                let horiz = dist * self.cam_pitch.cos();
                let elev = (dist * self.cam_pitch.sin()).max(0.8);
                (
                    Vec3::new(self.cam_yaw.sin() * horiz, elev, self.cam_yaw.cos() * horiz),
                    38.0,
                )
            }
            SkyView::Front => (Vec3::new(0.0, h * 0.45, dist * 1.32), 25.0),
            SkyView::Side => (Vec3::new(dist * 1.32, h * 0.45, 0.0), 25.0),
        };
        Camera3D::look_at(pos, target, Vec3::new(0.0, 1.0, 0.0), fov, cw, ch)
    }

    fn cell_world(&self, gx: f32, gy: f32, gz: f32) -> Vec3 {
        let half = (self.puzzle.size as f32 - 1.0) * 0.5;
        Vec3::new(gx - half, gy, gz - half)
    }

    fn pick_cell(&self, sx: f32, sy: f32, cw: u32, ch: u32) -> Option<(i8, i8)> {
        let cam = self.camera(cw, ch);
        let hit = cam.ray_plane_y(sx, sy, cw as f32, ch as f32, 0.0)?;
        let half = (self.puzzle.size as f32 - 1.0) * 0.5;
        let gx = (hit.x + half).round() as i8;
        let gz = (hit.z + half).round() as i8;
        if gx >= 0 && gz >= 0 && gx < self.puzzle.size && gz < self.puzzle.size {
            Some((gx, gz))
        } else {
            None
        }
    }

    fn bit(&self, x: i8, y: i8, z: i8) -> u128 {
        let n = self.puzzle.size as u32;
        1u128 << (((y as u32 * n) + z as u32) * n + x as u32)
    }

    fn clamp(&self, voxels: &[Voxel], x: i8, z: i8) -> (i8, i8) {
        let (w, _, d) = sky_extent(voxels);
        (
            x.clamp(0, (self.puzzle.size - w).max(0)),
            z.clamp(0, (self.puzzle.size - d).max(0)),
        )
    }

    fn fits(&self, voxels: &[Voxel], x: i8, z: i8) -> bool {
        let (w, _, d) = sky_extent(voxels);
        x >= 0 && z >= 0 && x + w <= self.puzzle.size && z + d <= self.puzzle.size
    }

    fn drop_piece(&self, occupied: u128, voxels: &[Voxel], x: i8, z: i8) -> Option<(i8, u128)> {
        let (_, ht, _) = sky_extent(voxels);
        let collides = |y0: i8| {
            voxels.iter().any(|v| {
                let y = y0 + v[1];
                y < self.puzzle.height && occupied & self.bit(x + v[0], y, z + v[2]) != 0
            })
        };
        let mut y0 = self.puzzle.height;
        while y0 > 0 && !collides(y0 - 1) {
            y0 -= 1;
        }
        if y0 + ht > self.puzzle.height {
            return None;
        }
        let mask = voxels
            .iter()
            .fold(0u128, |m, v| m | self.bit(x + v[0], y0 + v[1], z + v[2]));
        Some((y0, mask))
    }

    fn settle_state(&self, st: &SkyBoardState) -> Option<(u128, Vec<Option<i8>>)> {
        let mut occupied = 0u128;
        let mut heights = vec![None; self.puzzle.pieces.len()];
        for &p in &st.order {
            let at = st.placed[p]?;
            let voxels = sky_rotate(&self.puzzle.pieces[p].voxels, at.r);
            if !self.fits(&voxels, at.x, at.z) {
                return None;
            }
            let (y, mask) = self.drop_piece(occupied, &voxels, at.x, at.z)?;
            occupied |= mask;
            heights[p] = Some(y);
        }
        Some((occupied, heights))
    }

    fn front_proj(&self, occupied: u128) -> Vec<Vec<u8>> {
        (0..self.puzzle.height)
            .map(|y| {
                (0..self.puzzle.size)
                    .map(|x| {
                        (0..self.puzzle.size).any(|z| occupied & self.bit(x, y, z) != 0) as u8
                    })
                    .collect()
            })
            .collect()
    }

    fn side_proj(&self, occupied: u128) -> Vec<Vec<u8>> {
        (0..self.puzzle.height)
            .map(|y| {
                (0..self.puzzle.size)
                    .map(|z| {
                        (0..self.puzzle.size).any(|x| occupied & self.bit(x, y, z) != 0) as u8
                    })
                    .collect()
            })
            .collect()
    }

    fn apply(&mut self, action: SkyAction) -> bool {
        self.last_err.clear();
        if let SkyAction::Undo = action {
            if let Some(prev) = self.history.pop() {
                self.state = prev;
                self.moves.push(action);
                return true;
            }
            return false;
        }
        let mut next = self.state.clone();
        match action {
            SkyAction::Place { p, x, z, r } => {
                if p >= self.puzzle.pieces.len() || next.placed[p].is_some() {
                    return false;
                }
                next.placed[p] = Some(SkyPlacement { x, z, r: r % 4 });
                next.order.push(p);
            }
            SkyAction::Move { p, x, z } => {
                let Some(at) = next.placed.get(p).copied().flatten() else {
                    return false;
                };
                next.placed[p] = Some(SkyPlacement { x, z, r: at.r });
                next.order.retain(|&q| q != p);
                next.order.push(p);
            }
            SkyAction::Rotate { p } => {
                let Some(at) = next.placed.get(p).copied().flatten() else {
                    return false;
                };
                let r = (at.r + 1) % 4;
                let (x, z) = self.clamp(&sky_rotate(&self.puzzle.pieces[p].voxels, r), at.x, at.z);
                next.placed[p] = Some(SkyPlacement { x, z, r });
                next.order.retain(|&q| q != p);
                next.order.push(p);
            }
            SkyAction::Remove { p } => {
                if next.placed.get_mut(p).and_then(|s| s.take()).is_none() {
                    return false;
                }
                next.order.retain(|&q| q != p);
            }
            SkyAction::Undo => unreachable!(),
        }
        if self.settle_state(&next).is_none() {
            self.last_err = "Piece exceeds island height there — try another square!".into();
            return false;
        }
        let prev = std::mem::replace(&mut self.state, next);
        self.history.push(prev);
        self.moves.push(action);
        if let Some(np) = self.state.placed.iter().position(|x| x.is_none()) {
            self.selected = np;
        }
        true
    }

    pub fn on_pointer(&mut self, kind: PointerEventKind, x: f32, y: f32, cw: u32, ch: u32) -> bool {
        match kind {
            PointerEventKind::Down => {
                self.drag_start = Some((x, y));
                self.drag_last = Some((x, y));
                self.dragging_cam = false;
                false
            }
            PointerEventKind::Move => {
                if let (Some((sx, sy)), Some((lx, ly))) = (self.drag_start, self.drag_last) {
                    if (x - sx).hypot(y - sy) > 6.0 {
                        self.dragging_cam = true;
                    }
                    if self.dragging_cam {
                        self.view = SkyView::Home;
                        self.cam_yaw -= (x - lx) * 0.011;
                        self.cam_pitch = (self.cam_pitch + (y - ly) * 0.008).clamp(0.14, 1.28);
                        self.drag_last = Some((x, y));
                        return true;
                    }
                    self.drag_last = Some((x, y));
                    return false;
                }
                let cell = self.pick_cell(x, y, cw, ch);
                if self.hover_cell != cell {
                    self.hover_cell = cell;
                    return true;
                }
                false
            }
            PointerEventKind::Up => {
                let was_drag = self.dragging_cam;
                self.drag_start = None;
                self.drag_last = None;
                self.dragging_cam = false;
                if was_drag {
                    return false;
                }
                let Some((gx, gz)) = self.pick_cell(x, y, cw, ch) else {
                    return false;
                };
                if self.selected >= self.puzzle.pieces.len() {
                    return false;
                }
                let p = self.selected;
                if self.state.placed[p].is_none() {
                    let vox = sky_rotate(&self.puzzle.pieces[p].voxels, self.preview_rot);
                    let (cx, cz) = self.clamp(&vox, gx, gz);
                    self.apply(SkyAction::Place {
                        p,
                        x: cx,
                        z: cz,
                        r: self.preview_rot,
                    })
                } else {
                    let r = self.state.placed[p].map(|pl| pl.r).unwrap_or(0);
                    let vox = sky_rotate(&self.puzzle.pieces[p].voxels, r);
                    let (cx, cz) = self.clamp(&vox, gx, gz);
                    self.apply(SkyAction::Move { p, x: cx, z: cz })
                }
            }
        }
    }

    pub fn on_key(&mut self, key: &str) -> bool {
        match key {
            "r" => self.on_tool("rotate"),
            "u" => self.on_tool("undo"),
            "backspace" | "delete" => self.on_tool("remove"),
            "1" => self.on_tool("view:home"),
            "2" => self.on_tool("view:front"),
            "3" => self.on_tool("view:side"),
            _ => false,
        }
    }

    pub fn on_tool(&mut self, id: &str) -> bool {
        if let Some(rest) = id.strip_prefix("piece:") {
            if let Ok(idx) = rest.parse::<usize>() {
                if idx < self.puzzle.pieces.len() {
                    self.selected = idx;
                    return true;
                }
            }
        }
        match id {
            "rotate" => {
                if self.selected < self.puzzle.pieces.len()
                    && self.state.placed[self.selected].is_some()
                {
                    self.apply(SkyAction::Rotate { p: self.selected })
                } else {
                    self.preview_rot = (self.preview_rot + 1) % 4;
                    true
                }
            }
            "remove" => {
                if self.selected < self.puzzle.pieces.len() {
                    self.apply(SkyAction::Remove { p: self.selected })
                } else {
                    false
                }
            }
            "undo" => self.apply(SkyAction::Undo),
            "view:home" => {
                self.view = SkyView::Home;
                true
            }
            "view:front" => {
                self.view = SkyView::Front;
                true
            }
            "view:side" => {
                self.view = SkyView::Side;
                true
            }
            _ => false,
        }
    }

    pub fn tools(&self) -> Vec<ToolButton> {
        let mut out = Vec::new();
        for (i, pc) in self.puzzle.pieces.iter().enumerate() {
            let mark = if self.state.placed[i].is_some() { "✓ " } else { "" };
            out.push(ToolButton {
                id: format!("piece:{i}"),
                label: format!("{mark}{}", pc.name),
                active: i == self.selected,
            });
        }
        out.push(ToolButton { id: "rotate".into(), label: "Rotate (R)".into(), active: false });
        out.push(ToolButton { id: "remove".into(), label: "Lift".into(), active: false });
        out.push(ToolButton { id: "undo".into(), label: "Undo".into(), active: false });
        out.push(ToolButton { id: "view:home".into(), label: "3D".into(), active: self.view == SkyView::Home });
        out.push(ToolButton { id: "view:front".into(), label: "Front".into(), active: self.view == SkyView::Front });
        out.push(ToolButton { id: "view:side".into(), label: "Side".into(), active: self.view == SkyView::Side });
        out
    }

    pub fn is_solved(&self) -> bool {
        if !self.state.placed.iter().all(Option::is_some) {
            return false;
        }
        let Some((occ, _)) = self.settle_state(&self.state) else {
            return false;
        };
        self.front_proj(occ) == self.puzzle.front && self.side_proj(occ) == self.puzzle.side
    }

    pub fn status_line(&self) -> String {
        if !self.last_err.is_empty() {
            return self.last_err.clone();
        }
        let placed = self.state.placed.iter().filter(|x| x.is_some()).count();
        let total = self.puzzle.pieces.len();
        let moves = self.moves.iter().filter(|a| !matches!(a, SkyAction::Undo)).count();
        if self.is_solved() {
            format!(
                "SOLVED! Both silhouettes match in {moves} moves (par {}) — click Submit Play!",
                self.puzzle.par_moves
            )
        } else {
            let cur = self.puzzle.pieces.get(self.selected).map(|p| p.name.as_str()).unwrap_or("Piece");
            format!(
                "Click island to drop {cur} (R rotates) · Placed {placed}/{total} · Moves {moves}/{}",
                self.puzzle.par_moves
            )
        }
    }

    pub fn build_play_json(&self) -> Option<Value> {
        if !self.is_solved() {
            return None;
        }
        let elapsed_ms = self.started_at.elapsed().as_millis().max(2000) as i64;
        Some(json!({ "moves": self.moves, "elapsed_ms": elapsed_ms }))
    }

    pub fn render(&self, cw: u32, ch: u32) -> Vec<u8> {
        let mut sc = Scene3D::new(cw, ch);
        // Exact GOLDEN sky palette from skyline/scene.ts!
        sc.fill_sky(
            hex_rgb("#2b2350"),
            hex_rgb("#c46a6a"),
            hex_rgb("#ffc27a"),
            hex_rgb("#355278"),
            0.52,
        );
        sc.sun_dir = Vec3::new(0.65, 0.55, 0.52).norm();
        sc.sun_color = hex_rgb("#ffe4b8");
        sc.hemi_sky = hex_rgb("#e9b498");
        sc.hemi_ground = hex_rgb("#4a3a50");
        sc.fog_color = hex_rgb("#e9a877");
        sc.fog_near = 18.0;
        sc.fog_far = 52.0;

        let cam = self.camera(cw, ch);
        let sz = self.puzzle.size;
        let ht = self.puzzle.height;
        let (occ, heights) = self
            .settle_state(&self.state)
            .unwrap_or((0, vec![None; self.puzzle.pieces.len()]));

        // Golden sun glow near horizon
        sc.glow_2d(cw as f32 * 0.74, ch as f32 * 0.24, 72.0, hex_rgb("#ffe2ad"), 0.65);

        // Sunlit Ocean Plane + Floating Sand/Grass Island Pedestal
        sc.quad_lit(
            &cam,
            Vec3::new(-14.0, -1.15, -14.0),
            Vec3::new(14.0, -1.15, -14.0),
            Vec3::new(14.0, -1.15, 14.0),
            Vec3::new(-14.0, -1.15, 14.0),
            hex_rgb("#2d5a7b"),
            0.95,
            false,
        );
        let span = sz as f32 * 0.5 + 0.55;
        // Sandstone cliff base
        sc.box_lit(
            &cam,
            Vec3::new(0.0, -0.45, 0.0),
            Vec3::new(span + 0.25, 0.35, span + 0.25),
            hex_rgb("#b88a62"),
            hex_rgb("#d6b286"),
            1.0,
        );
        // Meadow grass rim + stylized tiered evergreen pine trees flanking the island!
        sc.box_lit(
            &cam,
            Vec3::new(0.0, -0.08, 0.0),
            Vec3::new(span + 0.14, 0.08, span + 0.14),
            hex_rgb("#5e8c61"),
            hex_rgb("#78a876"),
            1.0,
        );
        for &(tx, tz, sc_t) in &[
            (-span - 0.15, -span - 0.10, 1.25),
            (0.2, -span - 0.35, 1.40),
            (span + 0.10, -span - 0.15, 1.10),
        ] {
            sc.cylinder_lit(&cam, Vec3::new(tx, 0.0, tz), 0.10 * sc_t, 0.45 * sc_t, 6, hex_rgb("#5c3a21"), hex_rgb("#754d2d"));
            sc.octahedron_lit(&cam, Vec3::new(tx, 0.72 * sc_t, tz), 0.48 * sc_t, 0.55 * sc_t, 0.48 * sc_t, hex_rgb("#3e6e24"), false);
            sc.octahedron_lit(&cam, Vec3::new(tx, 1.28 * sc_t, tz), 0.34 * sc_t, 0.45 * sc_t, 0.34 * sc_t, hex_rgb("#4f842c"), false);
        }

        // Crisp island building grid tiles
        for gz in 0..sz {
            for gx in 0..sz {
                let c = self.cell_world(gx as f32, 0.0, gz as f32);
                let hov = self.hover_cell == Some((gx, gz));
                let tile_col = if hov {
                    hex_rgb("#a7f3d0")
                } else if (gx + gz) % 2 == 0 {
                    hex_rgb("#d8ceb8")
                } else {
                    hex_rgb("#cbc0a8")
                };
                sc.box_lit(&cam, Vec3::new(c.x, -0.01, c.z), Vec3::new(0.47, 0.03, 0.47), hex_rgb("#8c816d"), tile_col, 1.0);
            }
        }

        // Placed 3D Architectural Buildings with Warm Facades + Dark Glass Windows!
        for (p, pl_opt) in self.state.placed.iter().enumerate() {
            if let (Some(pl), Some(y0)) = (pl_opt, heights[p]) {
                let facade = hex_rgb(SKY_FACADES[p % SKY_FACADES.len()]);
                let roof = mix3(facade, [1.0, 0.96, 0.9], 0.22);
                let win = if p == self.selected {
                    hex_rgb("#ffd9a0")
                } else {
                    hex_rgb("#3e4a63")
                };
                for v in sky_rotate(&self.puzzle.pieces[p].voxels, pl.r) {
                    let c = self.cell_world(
                        (pl.x + v[0]) as f32,
                        (y0 + v[1]) as f32 + 0.5,
                        (pl.z + v[2]) as f32,
                    );
                    sc.building_voxel(&cam, c, Vec3::new(0.46, 0.49, 0.46), facade, roof, win);
                }
            }
        }

        // Translucent Neon-Green 3D Hover Drop Ghost!
        if let (Some((hx, hz)), Some(pc)) = (self.hover_cell, self.puzzle.pieces.get(self.selected)) {
            let rot = self.state.placed[self.selected]
                .map(|pl| pl.r)
                .unwrap_or(self.preview_rot);
            let vox = sky_rotate(&pc.voxels, rot);
            let (gx, gz) = self.clamp(&vox, hx, hz);
            if let Some((y0, _)) = self.drop_piece(occ, &vox, gx, gz) {
                for v in vox {
                    let c = self.cell_world(
                        (gx + v[0]) as f32,
                        (y0 + v[1]) as f32 + 0.5,
                        (gz + v[2]) as f32,
                    );
                    sc.box_lit(&cam, c, Vec3::new(0.46, 0.48, 0.46), hex_rgb("#39ff14"), hex_rgb("#86efac"), 0.38);
                }
            }
        }

        // Top-left HUD badge + Grouped FRONT & SIDE Silhouette Cards (exact skyline.svelte layout!)
        let cur_front = self.front_proj(occ);
        let cur_side = self.side_proj(occ);
        sc.rect_2d(12, 10, 186, 42, [16, 16, 22, 188]);
        sc.rect_outline_2d(12, 10, 186, 42, 1, [255, 255, 255, 36]);
        sc.text_2d(20, 18, "SKYLINE  GENTLE", 1, [245, 245, 250, 250]);
        sc.text_2d(20, 34, &format!("MOVES {}/{}  PIECES {}", self.moves.len(), self.puzzle.par_moves, self.puzzle.pieces.len()), 1, [160, 235, 160, 235]);

        let cell = 14i32;
        let card_w = sz as i32 * (cell + 2) + 16;
        let card_h = ht as i32 * (cell + 2) + 26;
        let top_y = 58i32;
        // Front card (top-left under HUD)
        sc.rect_2d(12, top_y, card_w, card_h, [16, 16, 24, 180]);
        sc.rect_outline_2d(12, top_y, card_w, card_h, 1, [255, 255, 255, 40]);
        sc.text_2d(20, top_y + 7, "FRONT", 1, [240, 240, 248, 255]);
        for y in 0..ht as usize {
            let sy = top_y + 20 + (ht as usize - 1 - y) as i32 * (cell + 2);
            for x in 0..sz as usize {
                let sx = 20 + x as i32 * (cell + 2);
                let want = self.puzzle.front.get(y).and_then(|r| r.get(x)).copied().unwrap_or(0) > 0;
                let got = cur_front.get(y).and_then(|r| r.get(x)).copied().unwrap_or(0) > 0;
                let col = match (want, got) {
                    (true, true) => [57, 255, 20, 235],
                    (true, false) => [255, 210, 140, 125],
                    (false, true) => [255, 77, 94, 225],
                    (false, false) => [255, 255, 255, 20],
                };
                sc.rect_2d(sx, sy, cell, cell, col);
            }
        }
        // Side card directly next to Front card (top-left pair, matching skyline.svelte!)
        let sx0 = 12 + card_w + 8;
        sc.rect_2d(sx0, top_y, card_w, card_h, [16, 16, 24, 180]);
        sc.rect_outline_2d(sx0, top_y, card_w, card_h, 1, [255, 255, 255, 40]);
        sc.text_2d(sx0 + 8, top_y + 7, "SIDE", 1, [240, 240, 248, 255]);
        for y in 0..ht as usize {
            let sy = top_y + 20 + (ht as usize - 1 - y) as i32 * (cell + 2);
            for z in 0..sz as usize {
                let sx = sx0 + 8 + z as i32 * (cell + 2);
                let want = self.puzzle.side.get(y).and_then(|r| r.get(z)).copied().unwrap_or(0) > 0;
                let got = cur_side.get(y).and_then(|r| r.get(z)).copied().unwrap_or(0) > 0;
                let col = match (want, got) {
                    (true, true) => [57, 255, 20, 235],
                    (true, false) => [255, 210, 140, 125],
                    (false, true) => [255, 77, 94, 225],
                    (false, false) => [255, 255, 255, 20],
                };
                sc.rect_2d(sx, sy, cell, cell, col);
            }
        }

        sc.px
    }
}

// ============================================================================
// 3. DRIFT — 3D Sunset Sandstone Canyon Chase-Cam (`drift/scene.ts` + `look.ts`)
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct DriftGate {
    pub x: f64,
    pub w: f64,
    pub lo: f64,
    pub hi: f64,
    pub cy: f64,
    #[serde(default)]
    pub kind: String,
}
#[derive(Debug, Clone, Deserialize)]
pub struct DriftDraft {
    pub x0: f64,
    pub x1: f64,
    pub top: f64,
    pub lift: f64,
}
#[derive(Debug, Clone, Deserialize)]
pub struct DriftRing {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}
#[derive(Debug, Clone, Deserialize)]
pub struct DriftBend {
    pub amp: f64,
    pub len: f64,
    pub phase: f64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct DriftCourse {
    pub level: u8,
    #[serde(default)]
    pub look: Option<u32>,
    pub step: f64,
    pub floor: Vec<f64>,
    pub ceiling: Vec<f64>,
    pub start_y: f64,
    pub gates: Vec<DriftGate>,
    #[serde(default)]
    pub drafts: Vec<DriftDraft>,
    pub rings: Vec<DriftRing>,
    #[serde(default)]
    pub bends: Vec<DriftBend>,
    pub finish: f64,
    pub par_ms: i64,
}

pub struct DriftFlight {
    pub tick: u32,
    pub x: f64,
    pub y: f64,
    pub v: f64,
    pub p: f64,
    pub respawn: u32,
    pub crashes: u32,
    pub got: Vec<bool>,
    pub rings: u32,
    pub close_calls: u32,
    pub skims: u32,
    skim_ticks: u32,
    pub next_gate: usize,
    checkpoint: (f64, f64),
    checkpoint_crashes: u32,
    min_clear: f64,
    pub finished: bool,
}

fn d_clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo { lo } else if v > hi { hi } else { v }
}

fn d_sample(profile: &[f64], step: f64, x: f64) -> f64 {
    if profile.is_empty() { return 0.0; }
    let last = profile.len() - 1;
    let at = x / step;
    if at <= 0.0 { return profile[0]; }
    let i = at.floor() as usize;
    if i >= last { return profile[last]; }
    let t = at - i as f64;
    profile[i] + (profile[i + 1] - profile[i]) * t
}

static NEXT_DRIFT_SCENE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

struct BevyDriftSlot {
    course_id: u64,
    reset_seq: u64,
    scene: forma_bevy::drift::BevyDriftScene,
}

thread_local! {
    static BEVY_DRIFT_CACHE: std::cell::RefCell<std::mem::ManuallyDrop<Option<BevyDriftSlot>>> =
        const { std::cell::RefCell::new(std::mem::ManuallyDrop::new(None)) };
}

impl DriftCourse {
    fn to_bevy_data(&self) -> forma_bevy::drift::DriftCourseData {
        forma_bevy::drift::DriftCourseData {
            level: self.level,
            look: self.look.unwrap_or(3),
            step: self.step,
            floor: self.floor.clone(),
            ceiling: self.ceiling.clone(),
            start_y: self.start_y,
            gates: self
                .gates
                .iter()
                .map(|g| forma_bevy::drift::DriftGateData {
                    x: g.x,
                    w: g.w,
                    lo: g.lo,
                    hi: g.hi,
                    cy: g.cy,
                    kind: g.kind.clone(),
                })
                .collect(),
            drafts: self
                .drafts
                .iter()
                .map(|d| forma_bevy::drift::DriftDraftData {
                    x0: d.x0,
                    x1: d.x1,
                    top: d.top,
                    lift: d.lift,
                })
                .collect(),
            rings: self
                .rings
                .iter()
                .map(|r| forma_bevy::drift::DriftRingData {
                    x: r.x,
                    y: r.y,
                    r: r.r,
                })
                .collect(),
            bends: self
                .bends
                .iter()
                .map(|b| forma_bevy::drift::DriftBendData {
                    amp: b.amp,
                    len: b.len,
                    phase: b.phase,
                })
                .collect(),
            finish: self.finish,
            par_ms: self.par_ms,
        }
    }
}

impl DriftFlight {
    fn new(course: &DriftCourse) -> Self {
        Self {
            tick: 0,
            x: 0.0,
            y: course.start_y,
            v: 26.0,
            p: 0.0,
            respawn: 0,
            crashes: 0,
            got: vec![false; course.rings.len()],
            rings: 0,
            close_calls: 0,
            skims: 0,
            skim_ticks: 0,
            next_gate: 0,
            checkpoint: (0.0, course.start_y),
            checkpoint_crashes: 0,
            min_clear: 1.0e9,
            finished: false,
        }
    }

    fn step(&mut self, course: &DriftCourse, hold: bool) {
        if self.finished { return; }
        const DT: f64 = 1.0 / 60.0;
        self.tick += 1;
        if self.respawn > 0 {
            self.respawn -= 1;
            return;
        }
        let (px, py) = (self.x, self.y);
        if hold && self.v >= 13.0 {
            let lift = d_clamp(self.v / 24.0, 0.45, 1.3);
            self.p = self.p + 2.1 * lift * DT;
        } else {
            self.p = self.p - 1.8 * DT;
        }
        if self.v < 13.0 { self.p = self.p - 2.4 * DT; }
        self.p = d_clamp(self.p, -0.82, 0.78);
        self.v = self.v + (2.5 - 13.0 * self.p - 0.0034 * self.v * self.v) * DT;
        self.v = d_clamp(self.v, 9.0, 72.0);
        let forward = (1.0 - self.p * self.p).sqrt();
        self.x = self.x + self.v * forward * DT;
        self.y = self.y + self.v * self.p * DT;
        for d in &course.drafts {
            if self.x >= d.x0 && self.x < d.x1 && self.y < d.top {
                self.y = self.y + d.lift * DT;
            }
        }
        let ceiling = d_sample(&course.ceiling, course.step, self.x) - 8.0;
        if self.y > ceiling {
            self.y = ceiling;
            if self.p > 0.0 { self.p = 0.0; }
        }
        for (i, ring) in course.rings.iter().enumerate() {
            if !self.got[i] && px < ring.x && ring.x <= self.x {
                let at = py + (self.y - py) * ((ring.x - px) / (self.x - px));
                if (at - ring.y).abs() <= ring.r {
                    self.got[i] = true;
                    self.rings += 1;
                }
            }
        }
        let ground = d_sample(&course.floor, course.step, self.x);
        if self.y - ground < 4.5 && self.v >= 30.0 {
            self.skim_ticks += 1;
            if self.skim_ticks % 30 == 0 { self.skims += 1; }
        } else {
            self.skim_ticks = 0;
        }
        let mut crashed = self.y - 0.9 < ground;
        if let Some(gate) = course.gates.get(self.next_gate) {
            let start = gate.x - gate.w / 2.0;
            let end = gate.x + gate.w / 2.0;
            if self.x >= start && self.x <= end {
                if self.y - 0.9 < gate.lo || self.y + 0.9 > gate.hi {
                    crashed = true;
                } else {
                    let clear = (self.y - 0.9 - gate.lo).min(gate.hi - self.y - 0.9);
                    if clear < self.min_clear { self.min_clear = clear; }
                }
            } else if self.x > end && !crashed {
                if self.min_clear < 1.5 { self.close_calls += 1; }
                self.checkpoint = (gate.x + gate.w / 2.0, gate.cy);
                self.checkpoint_crashes = 0;
                self.next_gate += 1;
                self.min_clear = 1.0e9;
            }
        }
        if crashed {
            self.crashes += 1;
            self.checkpoint_crashes += 1;
            if self.checkpoint_crashes >= 3 {
                if let Some(gate) = course.gates.get(self.next_gate) {
                    self.checkpoint = (gate.x + gate.w / 2.0, gate.cy);
                    self.checkpoint_crashes = 0;
                    self.next_gate += 1;
                } else {
                    self.checkpoint.0 = (self.checkpoint.0 + 60.0).min(course.finish);
                    self.checkpoint_crashes = 0;
                }
            }
            self.x = self.checkpoint.0;
            self.y = self.checkpoint.1;
            self.v = 26.0;
            self.p = 0.0;
            self.respawn = 54;
            self.skim_ticks = 0;
            self.min_clear = 1.0e9;
            return;
        }
        if self.x >= course.finish {
            self.finished = true;
        }
    }
}

pub struct DriftState {
    pub course: DriftCourse,
    pub flight: DriftFlight,
    pub running: bool,
    hold: bool,
    recorded_hold: bool,
    toggles: Vec<u32>,
    course_id: u64,
    reset_seq: u64,
}

impl DriftState {
    pub fn new(course: DriftCourse) -> Self {
        let flight = DriftFlight::new(&course);
        let course_id = NEXT_DRIFT_SCENE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self {
            course,
            flight,
            running: false,
            hold: false,
            recorded_hold: false,
            toggles: Vec::new(),
            course_id,
            reset_seq: 0,
        }
    }

    fn reset(&mut self) {
        self.flight = DriftFlight::new(&self.course);
        self.running = false;
        self.hold = false;
        self.recorded_hold = false;
        self.toggles.clear();
        self.reset_seq = self.reset_seq.wrapping_add(1);
    }

    pub fn on_pointer(&mut self, kind: PointerEventKind) -> bool {
        match kind {
            PointerEventKind::Down => {
                if !self.running && !self.flight.finished {
                    self.running = true;
                }
                self.hold = true;
                true
            }
            PointerEventKind::Up => {
                self.hold = false;
                true
            }
            PointerEventKind::Move => false,
        }
    }

    pub fn on_key(&mut self, key: &str) -> bool {
        match key {
            "space" | "up" | "w" => {
                if !self.running && !self.flight.finished {
                    self.running = true;
                    self.hold = true;
                } else {
                    self.hold = !self.hold;
                }
                true
            }
            "r" => { self.reset(); true }
            _ => false,
        }
    }

    pub fn on_tool(&mut self, id: &str) -> bool {
        match id {
            "toggle_run" => {
                if self.flight.finished { self.reset(); self.running = true; } else { self.running = !self.running; }
                true
            }
            "toggle_lift" => {
                if !self.running && !self.flight.finished { self.running = true; }
                self.hold = !self.hold;
                true
            }
            "reset" => { self.reset(); true }
            _ => false,
        }
    }

    pub fn tick_frame(&mut self) -> bool {
        if !self.running || self.flight.finished { return false; }
        for _ in 0..2 {
            if self.flight.finished { break; }
            if self.hold != self.recorded_hold {
                self.toggles.push(self.flight.tick);
                self.recorded_hold = self.hold;
            }
            self.flight.step(&self.course, self.hold);
        }
        if self.flight.finished { self.running = false; }
        true
    }

    pub fn tools(&self) -> Vec<ToolButton> {
        vec![
            ToolButton {
                id: "toggle_run".into(),
                label: if self.flight.finished { "Fly Again".into() } else if self.running { "Pause".into() } else { "▶ Launch Glider".into() },
                active: self.running,
            },
            ToolButton {
                id: "toggle_lift".into(),
                label: if self.hold { "▲ Climbing (Hold)".into() } else { "▼ Diving (Hold Mouse)".into() },
                active: self.hold,
            },
            ToolButton { id: "reset".into(), label: "Reset (R)".into(), active: false },
        ]
    }

    pub fn status_line(&self) -> String {
        let pct = ((self.flight.x / self.course.finish.max(1.0)) * 100.0).clamp(0.0, 100.0) as i32;
        let secs = self.flight.tick as f64 / 60.0;
        if self.flight.finished {
            format!("FINISHED in {secs:.2}s · Rings {} · Crashes {} — click Submit Play!", self.flight.rings, self.flight.crashes)
        } else if !self.running {
            format!("HOLD mouse anywhere on the canyon to launch & climb, RELEASE to dive · Par {:.1}s", self.course.par_ms as f64 / 1000.0)
        } else {
            format!("{pct}% · {secs:.1}s · {:.0} m/s · Rings {}/{} · Crashes {}", self.flight.v, self.flight.rings, self.course.rings.len(), self.flight.crashes)
        }
    }

    pub fn build_play_json(&self) -> Option<Value> {
        if !self.flight.finished { return None; }
        Some(json!({ "t": self.toggles }))
    }

    pub fn render(&self, cw: u32, ch: u32) -> Vec<u8> {
        let mode = if self.flight.finished {
            forma_bevy::drift::DriftMode::Coast
        } else if self.running {
            forma_bevy::drift::DriftMode::Fly
        } else {
            forma_bevy::drift::DriftMode::Idle
        };
        let pose = forma_bevy::drift::DriftPose {
            x: self.flight.x,
            y: self.flight.y,
            p: self.flight.p,
            v: self.flight.v,
            holding: self.hold,
            hidden: self.flight.respawn > 0,
            mode,
        };
        let dt = if self.running { 1.0 / 30.0 } else { 1.0 / 60.0 };

        let rgba_opt = BEVY_DRIFT_CACHE.with(|cell| {
            let mut slot = cell.borrow_mut();
            let rebuild = match slot.as_ref() {
                Some(s) => s.course_id != self.course_id,
                None => true,
            };
            if rebuild {
                let data = self.course.to_bevy_data();
                **slot = Some(BevyDriftSlot {
                    course_id: self.course_id,
                    reset_seq: self.reset_seq,
                    scene: forma_bevy::drift::BevyDriftScene::new(data, cw, ch),
                });
            }
            let entry = slot.as_mut().unwrap();
            entry.scene.resize(cw, ch);
            if entry.reset_seq != self.reset_seq {
                entry.reset_seq = self.reset_seq;
                entry.scene.reset_camera();
            }
            entry.scene.render_pose(pose, &self.flight.got, dt)
        });

        rgba_opt.unwrap_or_else(|| vec![0u8; (cw * ch * 4) as usize])
    }
}

// ============================================================================
// 4. GALE — 3D Sunlit Ocean Chase-Cam Sailboat Regatta (`gale/scene.ts`)
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct GaleMark {
    pub x: f64,
    pub y: f64,
    pub ox: f64,
    pub oy: f64,
    pub side: i8,
}
#[derive(Debug, Clone, Deserialize)]
pub struct GaleField {
    pub x0: f64,
    pub y0: f64,
    pub cell: f64,
    pub cols: usize,
    pub rows: usize,
    pub u: Vec<f64>,
    pub v: Vec<f64>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct GaleGust {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub r: f64,
    pub k: f64,
}
#[derive(Debug, Clone, Deserialize)]
pub struct GaleStart {
    pub x: f64,
    pub y: f64,
    pub hx: f64,
    pub hy: f64,
    pub v: f64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct GaleCourse {
    pub level: u8,
    #[serde(default)]
    pub look: u32,
    pub wind_from: f64,
    pub wind_speed: f64,
    pub start: GaleStart,
    pub line: [[f64; 2]; 2],
    pub marks: Vec<GaleMark>,
    pub field: GaleField,
    pub gusts: Vec<GaleGust>,
    pub shifts: Vec<[f64; 2]>,
    pub par_ms: i64,
    pub par_moves: i32,
}

const G_POLAR_C: [f64; 10] = [-1.0, -0.94, -0.707, -0.342, 0.0, 0.342, 0.616, 0.707, 0.8, 1.0];
const G_POLAR_K: [f64; 10] = [0.62, 0.72, 0.88, 0.98, 0.95, 0.88, 0.74, 0.64, 0.0, 0.0];

fn g_polar(c: f64) -> f64 {
    if c <= G_POLAR_C[0] { return G_POLAR_K[0]; }
    for i in 1..G_POLAR_C.len() {
        if c <= G_POLAR_C[i] {
            let t = (c - G_POLAR_C[i - 1]) / (G_POLAR_C[i] - G_POLAR_C[i - 1]);
            return G_POLAR_K[i - 1] + (G_POLAR_K[i] - G_POLAR_K[i - 1]) * t;
        }
    }
    0.0
}
fn g_ideal_trim(c: f64) -> f64 { d_clamp((0.78 - c) / 1.7, 0.0, 1.0) }
fn g_trim_eff(trim: f64, ideal: f64) -> f64 {
    let d = trim - ideal;
    let loss = if d > 0.0 { 1.6 * d + 1.5 * d * d } else { -0.8 * d + 0.8 * d * d };
    d_clamp(1.0 - loss, 0.15, 1.0)
}
fn g_wind(course: &GaleCourse, x: f64, y: f64, tick: u32) -> (f64, f64) {
    let f = &course.field;
    if f.cols < 2 || f.rows < 2 { return (0.0, -course.wind_speed.max(5.0)); }
    let gx = d_clamp((x - f.x0) / f.cell, 0.0, (f.cols - 1) as f64);
    let gy = d_clamp((y - f.y0) / f.cell, 0.0, (f.rows - 1) as f64);
    let i = (gx.floor() as usize).min(f.cols - 2);
    let j = (gy.floor() as usize).min(f.rows - 2);
    let tx = gx - i as f64;
    let ty = gy - j as f64;
    let a = j * f.cols + i;
    let b = a + f.cols;
    let u = (f.u[a] + (f.u[a + 1] - f.u[a]) * tx) * (1.0 - ty) + (f.u[b] + (f.u[b + 1] - f.u[b]) * tx) * ty;
    let v = (f.v[a] + (f.v[a + 1] - f.v[a]) * tx) * (1.0 - ty) + (f.v[b] + (f.v[b + 1] - f.v[b]) * tx) * ty;
    let t = tick as f64 / 60.0;
    let mut factor = 1.0;
    for gust in &course.gusts {
        let dx = x - (gust.x + gust.vx * t);
        let dy = y - (gust.y + gust.vy * t);
        let d2 = dx * dx + dy * dy;
        let r2 = gust.r * gust.r;
        if d2 < r2 {
            let ff = 1.0 - d2 / r2;
            factor += gust.k * ff * ff;
        }
    }
    if course.shifts.len() >= 2 {
        let at = d_clamp(t / 12.0, 0.0, (course.shifts.len() - 1) as f64);
        let k = (at.floor() as usize).min(course.shifts.len() - 2);
        let tt = at - k as f64;
        let c = course.shifts[k][0] + (course.shifts[k + 1][0] - course.shifts[k][0]) * tt;
        let s = course.shifts[k][1] + (course.shifts[k + 1][1] - course.shifts[k][1]) * tt;
        ((u * c - v * s) * factor, (u * s + v * c) * factor)
    } else {
        (u * factor, v * factor)
    }
}
fn g_side_of(hx: f64, hy: f64, fx: f64, fy: f64) -> i32 { if hx * fy - hy * fx >= 0.0 { -1 } else { 1 } }
fn g_rounds(mark: &GaleMark, px: f64, py: f64, qx: f64, qy: f64) -> bool {
    let (ax, ay) = (px - mark.x, py - mark.y);
    let (bx, by) = (qx - mark.x, qy - mark.y);
    let side = mark.side as f64;
    let before = (mark.ox * ay - mark.oy * ax) * side;
    let after = (mark.ox * by - mark.oy * bx) * side;
    before < 0.0 && after >= 0.0 && mark.ox * bx + mark.oy * by > 0.0 && bx * bx + by * by < 55.0 * 55.0
}
fn g_crosses_line(course: &GaleCourse, px: f64, py: f64, qx: f64, qy: f64) -> bool {
    let [ax, ay] = course.line[0];
    let [bx, by] = course.line[1];
    let ex = bx - ax;
    let ey = by - ay;
    let s0 = ex * (py - ay) - ey * (px - ax);
    let s1 = ex * (qy - ay) - ey * (qx - ax);
    if (s0 < 0.0) == (s1 < 0.0) { return false; }
    let k = s0 / (s0 - s1);
    let ix = px + (qx - px) * k;
    let iy = py + (qy - py) * k;
    let along = ((ix - ax) * ex + (iy - ay) * ey) / (ex * ex + ey * ey);
    (0.0..=1.0).contains(&along)
}

pub struct GaleBoat {
    pub tick: u32,
    pub x: f64,
    pub y: f64,
    pub hx: f64,
    pub hy: f64,
    pub v: f64,
    pub trim: f64,
    pub side: i32,
    pub next_mark: usize,
    pub tacks: u32,
    pub gybes: u32,
    pub finished: bool,
    pub c: f64,
    pub off: f64,
}

impl GaleBoat {
    fn new(course: &GaleCourse) -> Self {
        let st = &course.start;
        let n = (st.hx * st.hx + st.hy * st.hy).sqrt().max(1e-6);
        let (wu, wv) = g_wind(course, st.x, st.y, 0);
        let ws = (wu * wu + wv * wv).sqrt().max(1e-6);
        let (hx, hy) = (st.hx / n, st.hy / n);
        let (fx, fy) = (-wu / ws, -wv / ws);
        let c = hx * fx + hy * fy;
        let trim = 6.0 / 32.0;
        Self { tick: 0, x: st.x, y: st.y, hx, hy, v: st.v, trim, side: g_side_of(hx, hy, fx, fy), next_mark: 0, tacks: 0, gybes: 0, finished: false, c, off: trim - g_ideal_trim(c) }
    }

    fn step(&mut self, course: &GaleCourse, steer: i32, sheet: u32) {
        if self.finished { return; }
        const DT: f64 = 1.0 / 60.0;
        self.tick += 1;
        let (px, py) = (self.x, self.y);
        let (wu, wv) = g_wind(course, self.x, self.y, self.tick);
        let ws = (wu * wu + wv * wv).sqrt().max(1e-6);
        let (fx, fy) = (-wu / ws, -wv / ws);
        if steer != 0 {
            let a = steer as f64 * (0.42 + 0.07 * self.v) * DT;
            let cos = 1.0 - a * a / 2.0;
            let sin = a - a * a * a / 6.0;
            let nx = self.hx * cos - self.hy * sin;
            let ny = self.hx * sin + self.hy * cos;
            let n = (nx * nx + ny * ny).sqrt();
            self.hx = nx / n;
            self.hy = ny / n;
        }
        let want = sheet as f64 / 32.0;
        if self.trim < want { self.trim = (self.trim + 0.9 * DT).min(want); } else if self.trim > want { self.trim = (self.trim - 0.9 * DT).max(want); }
        let c = self.hx * fx + self.hy * fy;
        let ideal = g_ideal_trim(c);
        let target = ws * g_polar(c) * g_trim_eff(self.trim, ideal);
        let rate = if target > self.v { 0.55 } else { 0.38 };
        self.v = (self.v + (target - self.v) * rate * DT - if steer != 0 { self.v * 0.12 * DT } else { 0.0 }).max(0.0);
        self.x += self.hx * self.v * DT;
        self.y += self.hy * self.v * DT;
        self.c = c;
        self.off = self.trim - ideal;
        let side = g_side_of(self.hx, self.hy, fx, fy);
        if side != self.side {
            self.side = side;
            if c > 0.0 { self.tacks += 1; } else { self.gybes += 1; }
        }
        if let Some(mark) = course.marks.get(self.next_mark) {
            if g_rounds(mark, px, py, self.x, self.y) { self.next_mark += 1; }
        } else if g_crosses_line(course, px, py, self.x, self.y) {
            self.finished = true;
        }
    }
}

pub struct GaleState {
    pub course: GaleCourse,
    pub boat: GaleBoat,
    pub running: bool,
    steer: i8,
    sheet: u8,
    auto_trim: bool,
    high_cam: bool,
    last_logged: (i8, u8),
    input_log: Vec<(u32, i8, u8)>,
    wake: VecDeque<(f64, f64)>,
}

impl GaleState {
    pub fn new(course: GaleCourse) -> Self {
        let boat = GaleBoat::new(&course);
        Self { course, boat, running: false, steer: 0, sheet: 6, auto_trim: true, high_cam: false, last_logged: (0, 6), input_log: Vec::new(), wake: VecDeque::with_capacity(90) }
    }

    fn reset(&mut self) {
        self.boat = GaleBoat::new(&self.course);
        self.running = false;
        self.steer = 0;
        self.sheet = 6;
        self.last_logged = (0, 6);
        self.input_log.clear();
        self.wake.clear();
    }

    pub fn on_pointer(&mut self, kind: PointerEventKind, x: f32, cw: u32) -> bool {
        match kind {
            PointerEventKind::Down => {
                if !self.running && !self.boat.finished { self.running = true; }
                let mid = cw as f32 * 0.5;
                self.steer = if x < mid - 24.0 { 1 } else if x > mid + 24.0 { -1 } else { 0 };
                true
            }
            PointerEventKind::Move => {
                if self.running && self.steer != 0 {
                    let mid = cw as f32 * 0.5;
                    self.steer = if x < mid - 24.0 { 1 } else if x > mid + 24.0 { -1 } else { 0 };
                    return true;
                }
                false
            }
            PointerEventKind::Up => { self.steer = 0; true }
        }
    }

    pub fn on_key(&mut self, key: &str) -> bool {
        match key {
            "left" | "a" => { if !self.boat.finished { self.running = true; } self.steer = if self.steer == 1 { 0 } else { 1 }; true }
            "right" | "d" => { if !self.boat.finished { self.running = true; } self.steer = if self.steer == -1 { 0 } else { -1 }; true }
            "up" | "w" => { self.auto_trim = false; self.sheet = self.sheet.saturating_sub(2); true }
            "down" | "s" => { self.auto_trim = false; self.sheet = (self.sheet + 2).min(32); true }
            "v" => { self.high_cam = !self.high_cam; true }
            "space" => { self.steer = 0; if !self.boat.finished { self.running = !self.running; } true }
            "r" => { self.reset(); true }
            _ => false,
        }
    }

    pub fn on_tool(&mut self, id: &str) -> bool {
        match id {
            "toggle_run" => { if self.boat.finished { self.reset(); self.running = true; } else { self.running = !self.running; } true }
            "port" => { self.running = true; self.steer = 1; true }
            "straight" => { self.steer = 0; true }
            "stbd" => { self.running = true; self.steer = -1; true }
            "autotrim" => { self.auto_trim = !self.auto_trim; true }
            "cam" => { self.high_cam = !self.high_cam; true }
            "reset" => { self.reset(); true }
            _ => false,
        }
    }

    pub fn tick_frame(&mut self) -> bool {
        if !self.running || self.boat.finished { return false; }
        for _ in 0..2 {
            if self.boat.finished { break; }
            if self.auto_trim { self.sheet = (g_ideal_trim(self.boat.c) * 32.0).round().clamp(0.0, 32.0) as u8; }
            if (self.steer, self.sheet) != self.last_logged {
                self.input_log.push((self.boat.tick, self.steer, self.sheet));
                self.last_logged = (self.steer, self.sheet);
            }
            self.boat.step(&self.course, self.steer as i32, self.sheet as u32);
            if self.boat.tick % 4 == 0 {
                if self.wake.len() >= 80 { self.wake.pop_front(); }
                self.wake.push_back((self.boat.x, self.boat.y));
            }
        }
        if self.boat.finished { self.running = false; }
        true
    }

    pub fn tools(&self) -> Vec<ToolButton> {
        vec![
            ToolButton { id: "toggle_run".into(), label: if self.boat.finished { "Race Again".into() } else if self.running { "Pause".into() } else { "▶ Start Race".into() }, active: self.running },
            ToolButton { id: "port".into(), label: "◄ Port".into(), active: self.steer == 1 },
            ToolButton { id: "straight".into(), label: "Hold".into(), active: self.steer == 0 },
            ToolButton { id: "stbd".into(), label: "Stbd ►".into(), active: self.steer == -1 },
            ToolButton { id: "autotrim".into(), label: if self.auto_trim { "Auto-Trim ON".into() } else { format!("Trim {}/32", self.sheet) }, active: self.auto_trim },
            ToolButton { id: "cam".into(), label: if self.high_cam { "High Cam".into() } else { "Chase Cam".into() }, active: self.high_cam },
            ToolButton { id: "reset".into(), label: "Reset".into(), active: false },
        ]
    }

    pub fn status_line(&self) -> String {
        let secs = self.boat.tick as f64 / 60.0;
        let sail = if self.boat.off > 0.14 { "LUFFING" } else if self.boat.off < -0.14 { "STALLED" } else { "OPTIMAL" };
        if self.boat.finished {
            format!("FINISHED in {secs:.2}s · Tacks {} · Gybes {} — click Submit Play!", self.boat.tacks, self.boat.gybes)
        } else {
            format!("Hold Left/Right on ocean (or A/D) to steer · Mark {}/{} · {:.1} m/s · Sail {sail} · {secs:.1}s", self.boat.next_mark, self.course.marks.len(), self.boat.v)
        }
    }

    pub fn build_play_json(&self) -> Option<Value> {
        if !self.boat.finished { return None; }
        Some(json!({ "i": self.input_log }))
    }

    pub fn render(&self, cw: u32, ch: u32) -> Vec<u8> {
        let mut sc = Scene3D::new(cw, ch);
        // Exact 7-day weather & ocean LOOKS from gale/look.ts (Sunday=0, Monday=1 Clear Morning, ..., Saturday=6)!
        let (zen, hor, sun_hex, deep_hex, scat_hex, fog_hex, land_hex, look_name) = match self.course.look % 7 {
            0 => ("#141c45", "#e49a8c", "#ffbf98", "#0f1838", "#3b4f7a", "#a98a9c", "#4b3f5c", "BLUE HOUR"),
            1 => ("#2c6cc0", "#cfe6f6", "#fff1d6", "#0b3a5c", "#1d8a9c", "#bcd8ec", "#5d7a4a", "CLEAR MORNING"),
            2 => ("#2470d0", "#d6ecf8", "#fff8ec", "#063f66", "#14a5b0", "#c6e0f0", "#3f7a44", "TRADE CLOUDS"),
            3 => ("#5582b6", "#f2d29a", "#ffd58c", "#1c3d50", "#5d8a7a", "#e8cf9e", "#7d6a4a", "GOLDEN HAZE"),
            4 => ("#26333f", "#93a6aa", "#fff0d0", "#132a30", "#2f6a64", "#8b9a9c", "#3c4a40", "SQUALL LINE"),
            5 => ("#28266a", "#ff8646", "#ffb064", "#1b1e44", "#6a4a6a", "#d9806a", "#4a2c40", "SUNSET FIRE"),
            _ => ("#18222c", "#6c7c88", "#d8e2ea", "#0d1f2a", "#1e4a54", "#62727e", "#34423c", "GALE WARNING"),
        };
        let hor_y = 0.37f32;
        sc.fill_sky(hex_rgb(zen), mix3(hex_rgb(zen), hex_rgb(hor), 0.55), hex_rgb(hor), hex_rgb(deep_hex), hor_y);
        sc.sun_dir = Vec3::new(0.22, 0.52, -0.82).norm();
        sc.sun_color = hex_rgb(sun_hex);
        sc.hemi_sky = hex_rgb(hor);
        sc.hemi_ground = hex_rgb(deep_hex);
        sc.fog_color = hex_rgb(fog_hex);
        sc.fog_near = 150.0;
        sc.fog_far = 640.0;

        // Bright sunlit ocean gradient & horizon reflection shimmer (matching gale/ocean.ts!)
        let wf = cw as f32;
        let hf = ch as f32;
        let deep = hex_rgb(deep_hex);
        let scat = hex_rgb(scat_hex);
        let fog_c = hex_rgb(fog_hex);
        let sun_c = hex_rgb(sun_hex);
        let t = self.boat.tick as f32 * 0.06;
        let hy0 = (hf * hor_y) as u32;
        for y in hy0..ch {
            let fy = ((y - hy0) as f32 / (ch - hy0).max(1) as f32).clamp(0.0, 1.0);
            let base = mix3(mix3(fog_c, scat, 0.55), mix3(deep, scat, 0.35), fy.powf(0.55));
            let row = (y * cw * 4) as usize;
            for x in 0..cw {
                let fx = (x as f32 / wf) - 0.5;
                let wave = ((fx * 34.0 + fy * 28.0 + t).sin() * (fx * 18.0 - fy * 42.0 - t * 0.7).cos()) * 0.5 + 0.5;
                let glint = ((-fx * fx * (18.0 + fy * 32.0)).exp() * (0.25 + 0.75 * wave)) * (1.0 - fy * 0.65);
                let col = [
                    (base[0] + scat[0] * wave * 0.14 + sun_c[0] * glint * 0.42).min(1.0),
                    (base[1] + scat[1] * wave * 0.16 + sun_c[1] * glint * 0.40).min(1.0),
                    (base[2] + scat[2] * wave * 0.14 + sun_c[2] * glint * 0.34).min(1.0),
                ];
                let i = row + (x * 4) as usize;
                sc.px[i] = (col[0] * 255.0) as u8;
                sc.px[i + 1] = (col[1] * 255.0) as u8;
                sc.px[i + 2] = (col[2] * 255.0) as u8;
                sc.px[i + 3] = 255;
            }
        }

        // Distant layered green tropical islands sitting right on the horizon (exact gale/scene.ts!)
        let land_c = hex_rgb(land_hex);
        let land_hi = mix3(land_c, hex_rgb(fog_hex), 0.28);
        let hy = (hf * hor_y) as i32;
        for &(cx_frac, w_frac, h_px) in &[(0.18f32, 0.24f32, 18.0f32), (0.66, 0.28, 28.0), (0.88, 0.20, 14.0)] {
            let icx = wf * cx_frac;
            let iw = wf * w_frac * 0.5;
            let x0 = (icx - iw).max(0.0) as i32;
            let x1 = (icx + iw).min(wf - 1.0) as i32;
            for x in x0..=x1 {
                let u = ((x as f32 - icx) / iw).clamp(-1.0, 1.0);
                let ridge = (1.0 - u * u).max(0.0).powf(1.3) * h_px * (0.8 + 0.2 * (u * 5.0).cos());
                let top_y = (hy - ridge as i32).max(0);
                for y in top_y..=hy {
                    let shade = mix3(land_hi, land_c, ((y - top_y) as f32 / ridge.max(1.0)).clamp(0.0, 1.0));
                    let i = ((y as u32 * cw + x as u32) * 4) as usize;
                    sc.px[i] = (shade[0] * 255.0) as u8;
                    sc.px[i + 1] = (shade[1] * 255.0) as u8;
                    sc.px[i + 2] = (shade[2] * 255.0) as u8;
                }
            }
        }

        // World: x = east, z = -north (matching gale/scene.ts `sx = x, sz = -y`)
        let bx = self.boat.x as f32;
        let bz = -(self.boat.y as f32);
        let hx = self.boat.hx as f32;
        let hz = -(self.boat.hy as f32);

        let cam = if self.high_cam {
            Camera3D::look_at(
                Vec3::new(bx - hx * 55.0, 125.0, bz - hz * 55.0),
                Vec3::new(bx + hx * 40.0, 0.0, bz + hz * 40.0),
                Vec3::new(0.0, 1.0, 0.0),
                48.0,
                cw,
                ch,
            )
        } else {
            // Exact Chase Cam from gale/scene.ts (`CHASE_DISTANCE=34, CHASE_LIFT=15, CHASE_AHEAD=30`)
            Camera3D::look_at(
                Vec3::new(bx - hx * 34.0, 15.0, bz - hz * 34.0),
                Vec3::new(bx + hx * 30.0, 3.0, bz + hz * 30.0),
                Vec3::new(0.0, 1.0, 0.0),
                46.0,
                cw,
                ch,
            )
        };

        // Start/Finish line + Committee Boat + Pin Buoy
        let l0 = Vec3::new(self.course.line[0][0] as f32, 0.8, -(self.course.line[0][1] as f32));
        let l1 = Vec3::new(self.course.line[1][0] as f32, 0.8, -(self.course.line[1][1] as f32));
        sc.beam_3d(&cam, l0, l1, 2.8, hex_rgb("#6ee7a8"), true, 0.72);
        sc.cylinder_lit(&cam, Vec3::new(l0.x, 0.0, l0.z), 1.6, 5.0, 6, hex_rgb("#ffd36b"), hex_rgb("#fff1c0"));
        sc.box_lit(&cam, Vec3::new(l1.x, 2.0, l1.z), Vec3::new(3.5, 2.0, 6.0), hex_rgb("#e2e8f0"), hex_rgb("#cbd5e1"), 1.0);

        // 3D Orange & Gold Spar Buoys + Iconic Glowing Yellow Vertical Gate Beacon Shaft!
        for (idx, m) in self.course.marks.iter().enumerate() {
            let mp = Vec3::new(m.x as f32, 0.0, -(m.y as f32));
            let active = idx == self.boat.next_mark;
            let done = idx < self.boat.next_mark;
            let col = if done { hex_rgb("#6ee7a8") } else if active { hex_rgb("#ffd36b") } else { hex_rgb("#ff7a1a") };
            sc.cylinder_lit(&cam, mp, 2.4, 7.5, 8, col, hex_rgb("#ffffff"));
            if active {
                // Tall warm sunlit vertical light pillar rising from the active gate (gale/markers.ts GateSheet!)
                let gate_mid = Vec3::new(
                    mp.x + m.ox as f32 * 18.0,
                    2.0,
                    mp.z - m.oy as f32 * 18.0,
                );
                if let Some((gx, gy, _)) = cam.project(gate_mid, wf, hf).or_else(|| cam.project(Vec3::new(mp.x, 4.0, mp.z), wf, hf)) {
                    let pillar_w = 48i32;
                    let x0 = (gx as i32 - pillar_w / 2).clamp(0, cw as i32 - pillar_w);
                    sc.rect_2d(x0, 0, pillar_w, (gy as i32).clamp(0, ch as i32), [255, 236, 172, 118]);
                    sc.rect_2d(x0 + 10, 0, pillar_w - 20, (gy as i32).clamp(0, ch as i32), [255, 248, 212, 138]);
                }
                sc.glow_3d(&cam, Vec3::new(mp.x, 7.5, mp.z), 9.0, hex_rgb("#ffd36b"), 0.72);
            }
        }

        // Trailing white foam wake behind transom
        for w in self.wake.iter().collect::<Vec<_>>().windows(2) {
            let p0 = Vec3::new(w[0].0 as f32, 0.4, -(w[0].1 as f32));
            let p1 = Vec3::new(w[1].0 as f32, 0.4, -(w[1].1 as f32));
            sc.beam_3d(&cam, p0, p1, 4.0, [0.94, 0.99, 1.0], true, 0.55);
        }

        // Detailed 3D White Yacht Sailboat (Hull + Deck + Cockpit + Mast + Billowing Cream Mainsail & Jib!)
        let rx = -hz;
        let rz = hx;
        let bow = Vec3::new(bx + hx * 7.4, 1.8, bz + hz * 7.4);
        let mid_l = Vec3::new(bx + hx * 0.5 - rx * 2.5, 1.6, bz + hz * 0.5 - rz * 2.5);
        let mid_r = Vec3::new(bx + hx * 0.5 + rx * 2.5, 1.6, bz + hz * 0.5 + rz * 2.5);
        let stern_l = Vec3::new(bx - hx * 5.2 - rx * 1.9, 1.5, bz - hz * 5.2 - rz * 1.9);
        let stern_r = Vec3::new(bx - hx * 5.2 + rx * 1.9, 1.5, bz - hz * 5.2 + rz * 1.9);
        let keel_b = Vec3::new(bx + hx * 1.5, -0.3, bz + hz * 1.5);
        // Sculpted white hull sides + bright deck + navy cockpit well
        sc.tri_lit(&cam, bow, mid_l, keel_b, hex_rgb("#e2e8f0"), 1.0, false);
        sc.tri_lit(&cam, bow, keel_b, mid_r, hex_rgb("#cbd5e1"), 1.0, false);
        sc.tri_lit(&cam, bow, mid_l, mid_r, hex_rgb("#f8fafc"), 1.0, false);
        sc.quad_lit(&cam, mid_l, mid_r, stern_r, stern_l, hex_rgb("#e8edf2"), 1.0, false);
        sc.box_lit(&cam, Vec3::new(bx - hx * 2.0, 1.65, bz - hz * 2.0), Vec3::new(1.1, 0.35, 1.8), hex_rgb("#1e293b"), hex_rgb("#334155"), 1.0);
        // Tall wooden/aluminum mast + boom + billowing cream/amber mainsail & jib
        let mast_base = Vec3::new(bx + hx * 1.4, 1.7, bz + hz * 1.4);
        let mast_top = Vec3::new(bx + hx * 1.1, 14.5, bz + hz * 1.1);
        sc.beam_3d(&cam, mast_base, mast_top, 2.8, hex_rgb("#94a3b8"), false, 1.0);
        let boom_ang = (0.16 + self.boat.trim as f32 * 1.15) * self.boat.side as f32;
        let bdx = -hx * boom_ang.cos() + rx * boom_ang.sin();
        let bdz = -hz * boom_ang.cos() + rz * boom_ang.sin();
        let clew = Vec3::new(mast_base.x + bdx * 6.8, 2.8, mast_base.z + bdz * 6.8);
        let belly = Vec3::new(mast_base.x + bdx * 3.4 + rx * 0.9 * self.boat.side as f32, 7.6, mast_base.z + bdz * 3.4 + rz * 0.9 * self.boat.side as f32);
        sc.tri_lit(&cam, mast_base, mast_top, belly, hex_rgb("#fffaf0"), 0.98, false);
        sc.tri_lit(&cam, mast_base, belly, clew, hex_rgb("#f5d7b0"), 0.96, false);
        sc.tri_lit(&cam, belly, mast_top, clew, hex_rgb("#fce7c8"), 0.96, false);
        let jib_clew = Vec3::new(bx + bdx * 2.4, 2.6, bz + bdz * 2.4);
        sc.tri_lit(&cam, bow, Vec3::new(mast_top.x, 11.8, mast_top.z), jib_clew, hex_rgb("#fffdf7"), 0.92, false);

        // Top-left HUD pill (`GALE  CLEAR MORNING`) matching gale.svelte
        sc.rect_2d(12, 10, 210, 44, [14, 24, 38, 175]);
        sc.rect_outline_2d(12, 10, 210, 44, 1, [255, 255, 255, 38]);
        sc.text_2d(20, 18, &format!("GALE  {look_name}"), 1, [245, 250, 255, 250]);
        sc.text_2d(
            20,
            34,
            &format!("GATE {}/{}  {:.0} KN", self.boat.next_mark.min(self.course.marks.len()), self.course.marks.len(), self.boat.v * 1.94),
            1,
            [140, 245, 170, 240],
        );

        // Bottom-left Circular Wind Compass Dial matching gale.svelte!
        let dcx = 48.0f32;
        let dcy = hf - 48.0;
        sc.circle_2d(dcx, dcy, 34.0, [10, 22, 36, 195]);
        sc.ring_2d(dcx, dcy, 34.0, 2.0, [148, 197, 235, 160]);
        sc.line_2d(dcx, dcy - 24.0, dcx, dcy + 16.0, 2.5, [255, 211, 107, 240]);
        sc.circle_2d(dcx, dcy, 4.0, [248, 250, 252, 255]);
        sc.text_2d(dcx as i32 - 16, dcy as i32 + 18, "WIND", 1, [200, 224, 244, 235]);

        // Bottom-right Dark Ocean Tactical Minimap matching gale.svelte!
        let rsz = 88i32;
        let rx0 = cw as i32 - rsz - 12;
        let ry0 = ch as i32 - rsz - 12;
        sc.rect_2d(rx0, ry0, rsz, rsz, [8, 18, 30, 185]);
        sc.rect_outline_2d(rx0, ry0, rsz, rsz, 1, [255, 255, 255, 42]);
        let rcx = rx0 as f32 + rsz as f32 * 0.5;
        let rcy = ry0 as f32 + rsz as f32 * 0.5;
        let rscale = 0.085f32;
        for (i, m) in self.course.marks.iter().enumerate() {
            let mx = (rcx + (m.x - self.boat.x) as f32 * rscale).clamp(rx0 as f32 + 6.0, (rx0 + rsz - 6) as f32);
            let my = (rcy - (m.y - self.boat.y) as f32 * rscale).clamp(ry0 as f32 + 6.0, (ry0 + rsz - 6) as f32);
            let col = if i == self.boat.next_mark { [255, 211, 107, 255] } else { [255, 122, 26, 200] };
            sc.circle_2d(mx, my, 3.2, col);
        }
        sc.circle_2d(rcx, rcy, 3.0, [57, 255, 20, 255]);
        sc.line_2d(rcx, rcy, rcx + hx * 10.0, rcy + hz * 10.0, 2.0, [255, 255, 255, 230]);

        sc.px
    }
}

// ============================================================================
// 5. OBSERVATORY — Full-Screen 3D Panoramic Star Dome (`observatory/scene.ts`)
// ============================================================================

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct ObsStar(pub f64, pub f64, pub f64, pub u8);

#[derive(Debug, Clone, Deserialize)]
pub struct ObsClue {
    pub text: String,
    pub count: Option<u8>,
    pub sealed: String,
}
#[derive(Debug, Clone, Deserialize)]
pub struct ObsFrame {
    pub az: f64,
    pub alt: f64,
}
#[derive(Debug, Clone, Deserialize)]
pub struct ObsSealed {
    pub name: String,
    pub stars: Vec<u16>,
    pub edges: Vec<[u16; 2]>,
    pub anchor: u16,
    pub frame: ObsFrame,
    pub radius: f64,
}
#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct ObsPuzzle {
    pub level: u8,
    pub stars: Vec<ObsStar>,
    pub clues: Vec<ObsClue>,
    pub par_moves: i32,
    pub par_seconds: i32,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(tag = "a", rename_all = "snake_case")]
pub enum ObsAction {
    Link { s: u16, t: u16 },
    Unlink { s: u16, t: u16 },
    Hint { c: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObsClueState {
    Open,
    Found,
    Revealed,
}

fn obs_fnv32(text: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in text.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

fn obs_unseal(text: &str, index: usize, hex: &str) -> Option<ObsSealed> {
    if hex.len() % 2 != 0 { return None; }
    let mut state = obs_fnv32(text) ^ (index as u32).wrapping_mul(0x9e37_79b9);
    let mut next_byte = || {
        state = state.wrapping_add(0x6d2b_79f5);
        let mut t = state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t = (t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61))) ^ t;
        ((t ^ (t >> 14)) & 0xff) as u8
    };
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for i in (0..hex.len()).step_by(2) {
        let b = u8::from_str_radix(&hex[i..i + 2], 16).ok()?;
        bytes.push(b ^ next_byte());
    }
    serde_json::from_slice(&bytes).ok()
}

fn obs_unit(az_deg: f64, alt_deg: f64) -> Vec3 {
    let az = az_deg.to_radians();
    let alt = alt_deg.to_radians();
    let ca = alt.cos();
    Vec3::new((az.sin() * ca) as f32, alt.sin() as f32, (-az.cos() * ca) as f32)
}

pub struct ObsNight {
    stars: usize,
    shapes: Vec<(Vec<u16>, Vec<[u16; 2]>)>,
    pub edges: BTreeSet<(u16, u16)>,
    pub locked: Vec<bool>,
    pub states: Vec<ObsClueState>,
    pub hints: Vec<u8>,
    pub lines: i32,
}

impl ObsNight {
    fn new(stars: usize, shapes: Vec<(Vec<u16>, Vec<[u16; 2]>)>) -> Self {
        let n = shapes.len();
        Self { stars, shapes, edges: BTreeSet::new(), locked: vec![false; stars], states: vec![ObsClueState::Open; n], hints: vec![0; n], lines: 0 }
    }
    pub fn done(&self) -> bool { !self.states.is_empty() && self.states.iter().all(|s| *s != ObsClueState::Open) }
    fn usable(&self, s: u16) -> bool { (s as usize) < self.stars && !self.locked[s as usize] }
    fn edge(s: u16, t: u16) -> (u16, u16) { (s.min(t), s.max(t)) }

    fn apply(&mut self, action: ObsAction) -> bool {
        match action {
            ObsAction::Link { s, t } => {
                if s == t || !self.usable(s) || !self.usable(t) || self.edges.len() >= 600 || !self.edges.insert(Self::edge(s, t)) { return false; }
                self.lines += 1;
                self.match_at(s);
                true
            }
            ObsAction::Unlink { s, t } => {
                if !self.usable(s) || !self.usable(t) || !self.edges.remove(&Self::edge(s, t)) { return false; }
                if self.match_at(s).is_none() { self.match_at(t); }
                true
            }
            ObsAction::Hint { c } => {
                if c >= self.shapes.len() || self.states[c] != ObsClueState::Open { return false; }
                self.hints[c] += 1;
                if self.hints[c] >= 3 {
                    let (stars, edges) = self.shapes[c].clone();
                    self.edges.retain(|&(a, b)| !stars.contains(&a) && !stars.contains(&b));
                    for &[a, b] in &edges { self.edges.insert((a, b)); }
                    self.lines += edges.len() as i32;
                    self.lock(c, ObsClueState::Revealed);
                }
                true
            }
        }
    }
    fn lock(&mut self, c: usize, st: ObsClueState) {
        self.states[c] = st;
        for &s in &self.shapes[c].0 { if (s as usize) < self.locked.len() { self.locked[s as usize] = true; } }
    }
    fn match_at(&mut self, star: u16) -> Option<usize> {
        let mut stars = BTreeSet::from([star]);
        let mut edges = BTreeSet::new();
        let mut q = VecDeque::from([star]);
        while let Some(at) = q.pop_front() {
            for &(a, b) in &self.edges {
                if a != at && b != at { continue; }
                edges.insert((a, b));
                let other = if a == at { b } else { a };
                if stars.insert(other) { q.push_back(other); }
            }
        }
        let c = (0..self.shapes.len()).find(|&c| {
            self.states[c] == ObsClueState::Open
                && self.shapes[c].1.len() == edges.len()
                && self.shapes[c].0.len() == stars.len()
                && self.shapes[c].0.iter().all(|s| stars.contains(s))
                && self.shapes[c].1.iter().all(|&[a, b]| edges.contains(&(a, b)))
        })?;
        self.lock(c, ObsClueState::Found);
        Some(c)
    }
}

pub struct ObservatoryState {
    pub puzzle: ObsPuzzle,
    sealed: Vec<Option<ObsSealed>>,
    pub night: ObsNight,
    moves: Vec<ObsAction>,
    active_clue: usize,
    cam_az: f32,
    cam_alt: f32,
    fov: f32,
    drag_star: Option<u16>,
    pan_last: Option<(f32, f32)>,
    drag_pos: (f32, f32),
    started_at: std::time::Instant,
}

const OBS_STAR_COLORS: &[&str] = &["#6f95ff", "#b3c6ff", "#f4f6ff", "#fff0d0", "#ffc27a", "#ff6248"];

impl ObservatoryState {
    pub fn new(puzzle: ObsPuzzle) -> Self {
        let sealed: Vec<Option<ObsSealed>> = puzzle.clues.iter().enumerate().map(|(i, c)| obs_unseal(&c.text, i, &c.sealed)).collect();
        let shapes = sealed.iter().map(|opt| match opt { Some(s) => (s.stars.clone(), s.edges.clone()), None => (Vec::new(), Vec::new()) }).collect();
        let night = ObsNight::new(puzzle.stars.len(), shapes);
        // Aim initial camera at natural horizon elevation so the rolling dark hills frame the bottom!
        let (cam_az, cam_alt) = sealed
            .first()
            .and_then(|o| o.as_ref())
            .map(|s| ((s.frame.az as f32 + 12.0) % 360.0, 19.0f32))
            .unwrap_or((0.0, 19.0));
        Self { puzzle, sealed, night, moves: Vec::new(), active_clue: 0, cam_az, cam_alt, fov: 58.0, drag_star: None, pan_last: None, drag_pos: (0.0, 0.0), started_at: std::time::Instant::now() }
    }

    fn camera(&self, cw: u32, ch: u32) -> Camera3D {
        let look = obs_unit(self.cam_az as f64, self.cam_alt as f64);
        Camera3D::look_at(Vec3::new(0.0, 0.0, 0.0), look, Vec3::new(0.0, 1.0, 0.0), self.fov, cw, ch)
    }

    fn hit_star(&self, x: f32, y: f32, cw: u32, ch: u32) -> Option<u16> {
        let cam = self.camera(cw, ch);
        let mut best: Option<(u16, f32)> = None;
        for (i, st) in self.puzzle.stars.iter().enumerate() {
            let p = obs_unit(st.0, st.1).mul(100.0);
            if let Some((sx, sy, _)) = cam.project(p, cw as f32, ch as f32) {
                let d = (sx - x).hypot(sy - y);
                if d <= 15.0 && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((i as u16, d));
                }
            }
        }
        best.map(|(i, _)| i)
    }

    pub fn on_pointer(&mut self, kind: PointerEventKind, x: f32, y: f32, cw: u32, ch: u32) -> bool {
        match kind {
            PointerEventKind::Down => {
                self.drag_pos = (x, y);
                if let Some(s) = self.hit_star(x, y, cw, ch) {
                    self.drag_star = Some(s);
                    self.pan_last = None;
                } else {
                    self.drag_star = None;
                    self.pan_last = Some((x, y));
                }
                true
            }
            PointerEventKind::Move => {
                if self.drag_star.is_some() {
                    self.drag_pos = (x, y);
                    return true;
                }
                if let Some((lx, ly)) = self.pan_last {
                    let dx = x - lx;
                    let dy = y - ly;
                    self.pan_last = Some((x, y));
                    let deg_per_px = self.fov / ch.max(1) as f32;
                    self.cam_az = (self.cam_az - dx * deg_per_px).rem_euclid(360.0);
                    self.cam_alt = (self.cam_alt + dy * deg_per_px).clamp(8.0, 82.0);
                    return true;
                }
                false
            }
            PointerEventKind::Up => {
                self.pan_last = None;
                let Some(s) = self.drag_star.take() else { return false; };
                if let Some(t) = self.hit_star(x, y, cw, ch) {
                    if s != t {
                        let e = ObsNight::edge(s, t);
                        let act = if self.night.edges.contains(&e) { ObsAction::Unlink { s, t } } else { ObsAction::Link { s, t } };
                        if self.night.apply(act) {
                            self.moves.push(act);
                            if let Some(next_open) = self.night.states.iter().position(|st| *st == ObsClueState::Open) {
                                self.active_clue = next_open;
                            }
                        }
                    }
                }
                true
            }
        }
    }

    pub fn on_key(&mut self, key: &str) -> bool {
        match key {
            "left" | "a" => { self.cam_az = (self.cam_az - 18.0).rem_euclid(360.0); true }
            "right" | "d" => { self.cam_az = (self.cam_az + 18.0).rem_euclid(360.0); true }
            "up" | "w" => { self.cam_alt = (self.cam_alt + 10.0).clamp(8.0, 82.0); true }
            "down" | "s" => { self.cam_alt = (self.cam_alt - 10.0).clamp(8.0, 82.0); true }
            "h" => self.on_tool("hint"),
            _ => false,
        }
    }

    pub fn on_tool(&mut self, id: &str) -> bool {
        if let Some(rest) = id.strip_prefix("clue:") {
            if let Ok(idx) = rest.parse::<usize>() {
                if idx < self.puzzle.clues.len() { self.active_clue = idx; return true; }
            }
        }
        match id {
            "hint" => {
                let c = self.active_clue;
                let act = ObsAction::Hint { c };
                if self.night.apply(act) {
                    self.moves.push(act);
                    // Pan smoothly toward the hinted sky region!
                    if let Some(Some(s)) = self.sealed.get(c) {
                        self.cam_az = s.frame.az as f32;
                        self.cam_alt = (s.frame.alt as f32).clamp(12.0, 80.0);
                    }
                    return true;
                }
                false
            }
            "zoom_in" => { self.fov = (self.fov - 12.0).clamp(20.0, 84.0); true }
            "zoom_out" => { self.fov = (self.fov + 12.0).clamp(20.0, 84.0); true }
            _ => false,
        }
    }

    pub fn tools(&self) -> Vec<ToolButton> {
        let mut out = Vec::new();
        for (i, st) in self.night.states.iter().enumerate() {
            let tag = match st { ObsClueState::Found => "✓ ", ObsClueState::Revealed => "★ ", ObsClueState::Open => "" };
            out.push(ToolButton { id: format!("clue:{i}"), label: format!("{tag}Clue {}", i + 1), active: i == self.active_clue });
        }
        out.push(ToolButton { id: "hint".into(), label: format!("Hint ({}/3)", self.night.hints.get(self.active_clue).copied().unwrap_or(0)), active: false });
        out.push(ToolButton { id: "zoom_in".into(), label: "Zoom +".into(), active: false });
        out.push(ToolButton { id: "zoom_out".into(), label: "Zoom -".into(), active: false });
        out
    }

    pub fn status_line(&self) -> String {
        let found = self.night.states.iter().filter(|s| **s != ObsClueState::Open).count();
        let total = self.puzzle.clues.len();
        if self.night.done() {
            format!("ALL {total} CONSTELLATIONS CHARTED! Lines: {} — click Submit Play!", self.night.lines)
        } else if let Some(clue) = self.puzzle.clues.get(self.active_clue) {
            let cnt = clue.count.map(|n| format!(" ({n} stars)")).unwrap_or_default();
            format!("[{found}/{total}] Clue #{}{cnt}: \"{}\" (Drag sky to pan · Drag star→star to link)", self.active_clue + 1, clue.text)
        } else {
            "Drag sky to look around · Drag between stars to link.".into()
        }
    }

    pub fn build_play_json(&self) -> Option<Value> {
        if !self.night.done() { return None; }
        let elapsed_ms = self.started_at.elapsed().as_millis().max(2000) as i64;
        Some(json!({ "moves": self.moves, "elapsed_ms": elapsed_ms }))
    }

    pub fn render(&self, cw: u32, ch: u32) -> Vec<u8> {
        let mut sc = Scene3D::new(cw, ch);
        let cam = self.camera(cw, ch);
        // Full-screen panoramic night dome gradient (exact observatory/scene.ts zenith -> horizon + subtle Milky Way + warm town glow!)
        let wf = cw as f32;
        let hf = ch as f32;
        let zen = [0.008, 0.015, 0.042];
        let hor = [0.085, 0.125, 0.235];
        let mw_n = Vec3::new(0.42, 0.35, 0.84).norm();
        for y in 0..ch {
            let row = (y * cw * 4) as usize;
            let sy = y as f32 + 0.5;
            for x in (0..cw).step_by(2) {
                let (_, dir) = cam.unproject_ray(x as f32 + 0.5, sy, wf, hf);
                let az_rad = dir.x.atan2(dir.z);
                // Undulating rolling mountain horizon silhouette matching observatory/scene.ts!
                let ridge_y = 0.032
                    + 0.022 * (az_rad * 3.0 + 0.4).sin()
                    + 0.014 * (az_rad * 7.0 - 1.1).cos()
                    + 0.007 * (az_rad * 13.0).sin();
                let col = if dir.y < ridge_y {
                    [0.010, 0.014, 0.022]
                } else {
                    let h_above = (dir.y - ridge_y).clamp(0.0, 1.0);
                    let base = mix3(hor, zen, h_above.powf(0.45));
                    let band = (1.0 - dir.dot(mw_n).abs() * 3.6).clamp(0.0, 1.0);
                    let mw = band * band * 0.045;
                    let town = (dir.x.max(0.0) * (1.0 - h_above * 5.0).clamp(0.0, 1.0)).powf(2.0) * 0.07;
                    [
                        (base[0] + mw * 0.7 + town * 1.1).min(1.0),
                        (base[1] + mw * 0.85 + town * 0.7).min(1.0),
                        (base[2] + mw * 1.2 + town * 0.3).min(1.0),
                    ]
                };
                let r = (col[0] * 255.0) as u8;
                let g = (col[1] * 255.0) as u8;
                let b = (col[2] * 255.0) as u8;
                for dx in 0..2 {
                    if x + dx < cw {
                        let i = row + ((x + dx) * 4) as usize;
                        sc.px[i] = r;
                        sc.px[i + 1] = g;
                        sc.px[i + 2] = b;
                        sc.px[i + 3] = 255;
                    }
                }
            }
        }

        // 460 crisp fine pinprick background field stars across the dome (exact observatory/scene.ts look!)
        let mut rng: u32 = 0x9e37_79b9;
        let mut next_f = || -> f32 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            (rng as f32) / (u32::MAX as f32)
        };
        for _ in 0..460 {
            let az = next_f() * 360.0;
            let alt = 4.0 + next_f().powf(0.75) * 82.0;
            let p = obs_unit(az as f64, alt as f64).mul(100.0);
            if let Some((sx, sy, _)) = cam.project(p, wf, hf) {
                let xi = sx as i32;
                let yi = sy as i32;
                if xi >= 1 && yi >= 1 && xi < cw as i32 - 1 && yi < ch as i32 - 1 {
                    let bright = 0.35 + next_f() * 0.60;
                    let cidx = (next_f() * OBS_STAR_COLORS.len() as f32) as usize % OBS_STAR_COLORS.len();
                    let rgb = hex_rgb(OBS_STAR_COLORS[cidx]);
                    let i = ((yi as u32 * cw + xi as u32) * 4) as usize;
                    sc.px[i] = ((sc.px[i] as f32 + rgb[0] * 220.0 * bright).min(255.0)) as u8;
                    sc.px[i + 1] = ((sc.px[i + 1] as f32 + rgb[1] * 220.0 * bright).min(255.0)) as u8;
                    sc.px[i + 2] = ((sc.px[i + 2] as f32 + rgb[2] * 220.0 * bright).min(255.0)) as u8;
                }
            }
        }

        // Compass horizon markers (N / E / S / W)
        for (az, lbl) in [(0.0, "N"), (90.0, "E"), (180.0, "S"), (270.0, "W")] {
            if let Some((sx, sy, _)) = cam.project(obs_unit(az, 2.0).mul(100.0), wf, hf) {
                sc.text_2d(sx as i32 - 3, sy as i32 - 4, lbl, 1, [148, 163, 184, 180]);
            }
        }

        // Hint 1 patch & Hint 2 anchor reticle
        if let Some(Some(sealed)) = self.sealed.get(self.active_clue) {
            let h = self.night.hints.get(self.active_clue).copied().unwrap_or(0);
            if h >= 1 && self.night.states[self.active_clue] == ObsClueState::Open {
                if let Some((hx, hy, _)) = cam.project(obs_unit(sealed.frame.az, sealed.frame.alt).mul(100.0), wf, hf) {
                    let hr = ((sealed.radius as f32 / self.fov) * hf).clamp(28.0, 120.0);
                    sc.glow_2d(hx, hy, hr, hex_rgb("#ffbf3f"), 0.22);
                    sc.ring_2d(hx, hy, hr, 1.8, [255, 191, 63, 175]);
                }
            }
            if h >= 2 && self.night.states[self.active_clue] == ObsClueState::Open {
                if let Some(st) = self.puzzle.stars.get(sealed.anchor as usize) {
                    if let Some((ax, ay, _)) = cam.project(obs_unit(st.0, st.1).mul(100.0), wf, hf) {
                        sc.ring_2d(ax, ay, 12.0, 2.2, [57, 255, 20, 240]);
                    }
                }
            }
        }

        // Constellation edges with crisp printed-chart gaps around stars!
        for &(s, t) in &self.night.edges {
            if let (Some(a), Some(c)) = (self.puzzle.stars.get(s as usize), self.puzzle.stars.get(t as usize)) {
                let pa = obs_unit(a.0, a.1).mul(100.0);
                let pb = obs_unit(c.0, c.1).mul(100.0);
                if let (Some((ax, ay, _)), Some((bx, by, _))) = (cam.project(pa, wf, hf), cam.project(pb, wf, hf)) {
                    let dist = (bx - ax).hypot(by - ay).max(1.0);
                    let gap = (8.0 / dist).min(0.25);
                    let x0 = ax + (bx - ax) * gap;
                    let y0 = ay + (by - ay) * gap;
                    let x1 = bx - (bx - ax) * gap;
                    let y1 = by - (by - ay) * gap;
                    let locked = self.night.locked[s as usize] && self.night.locked[t as usize];
                    let col = if locked { [255, 191, 63, 240] } else { [127, 208, 255, 230] };
                    sc.line_2d(x0, y0, x1, y1, if locked { 2.6 } else { 2.0 }, col);
                }
            }
        }

        // Active star-to-star drag line
        if let Some(s) = self.drag_star {
            if let Some(a) = self.puzzle.stars.get(s as usize) {
                if let Some((ax, ay, _)) = cam.project(obs_unit(a.0, a.1).mul(100.0), wf, hf) {
                    sc.line_2d(ax, ay, self.drag_pos.0, self.drag_pos.1, 2.4, [57, 255, 20, 235]);
                }
            }
        }

        // Crisp Spectral Puzzle Stars with Delicate Halos (matching observatory/scene.ts!)
        for (i, st) in self.puzzle.stars.iter().enumerate() {
            let p = obs_unit(st.0, st.1).mul(100.0);
            if let Some((sx, sy, _)) = cam.project(p, wf, hf) {
                if sx < -12.0 || sy < -12.0 || sx > wf + 12.0 || sy > hf + 12.0 { continue; }
                let rgb = hex_rgb(OBS_STAR_COLORS[(st.3 as usize).min(OBS_STAR_COLORS.len() - 1)]);
                let rad = (3.4 - st.2 as f32 * 0.45).clamp(1.1, 2.6);
                sc.glow_2d(sx, sy, rad * 3.0, rgb, if self.night.locked[i] { 0.72 } else { 0.36 });
                sc.circle_2d(sx, sy, rad, [(rgb[0] * 255.0) as u8, (rgb[1] * 255.0) as u8, (rgb[2] * 255.0) as u8, 255]);
            }
        }

        // Found constellation names
        for (c, st) in self.night.states.iter().enumerate() {
            if *st != ObsClueState::Open {
                if let Some(Some(sealed)) = self.sealed.get(c) {
                    if let Some((lx, ly, _)) = cam.project(obs_unit(sealed.frame.az, sealed.frame.alt).mul(100.0), wf, hf) {
                        sc.text_2d(lx as i32 - 22, ly as i32 - 14, &sealed.name, 1, [255, 191, 63, 250]);
                    }
                }
            }
        }

        // Top-left HUD badge matching observatory.svelte
        sc.rect_2d(12, 10, 178, 42, [10, 14, 28, 175]);
        sc.rect_outline_2d(12, 10, 178, 42, 1, [255, 255, 255, 34]);
        sc.text_2d(20, 18, "OBSERVATORY  GENTLE", 1, [235, 240, 252, 245]);
        let found_cnt = self.night.states.iter().filter(|s| **s != ObsClueState::Open).count();
        sc.text_2d(20, 34, &format!("LINES {}/{}  FOUND {}/{}", self.night.edges.len(), self.puzzle.par_moves, found_cnt, self.puzzle.clues.len()), 1, [160, 215, 255, 235]);

        sc.px
    }
}

// ============================================================================
// 6. FOUNDRY — Warm Forge-Lit 3D Factory Floor (`foundry/scene.ts` + `sim.rs`)
// ============================================================================

const F_DX: [i32; 4] = [1, 0, -1, 0];
const F_DY: [i32; 4] = [0, 1, 0, -1];
fn f_left(d: u8) -> u8 { (d + 3) % 4 }
fn f_right(d: u8) -> u8 { (d + 1) % 4 }
fn f_back(d: u8) -> u8 { (d + 2) % 4 }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundryItem {
    pub s: u8,
    pub c: u8,
}

fn f_mix(base: u8, paint: u8) -> u8 {
    match base {
        0 => paint,
        _ if base == paint => base,
        1 | 2 | 3 => match (base.min(paint), base.max(paint)) {
            (1, 2) => 4, (2, 3) => 5, (1, 3) => 6, _ => 7,
        },
        4 if paint == 1 || paint == 2 => 4,
        5 if paint == 2 || paint == 3 => 5,
        6 if paint == 1 || paint == 3 => 6,
        _ => 7,
    }
}
fn f_blend(a: u8, b: u8) -> u8 {
    match (a, b) {
        _ if a == b => a,
        (0, _) => b,
        (_, 0) => a,
        (_, 1 | 2 | 3) => f_mix(a, b),
        (1 | 2 | 3, _) => f_mix(b, a),
        _ => 7,
    }
}
fn f_assemble(a: FoundryItem, b: FoundryItem) -> FoundryItem {
    let s = match (a.s.min(b.s), a.s.max(b.s)) {
        (1, 2) => 4, (2, 4) => 5, _ => 3,
    };
    FoundryItem { s, c: f_blend(a.c, b.c) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoundryKind { Belt, Press, Painter, Splitter, Merger, Assembler }
impl FoundryKind {
    fn price(self) -> i32 { match self { Self::Belt => 1, Self::Splitter | Self::Merger => 3, Self::Painter => 5, Self::Assembler => 6, Self::Press => 8 } }
    fn time(self) -> u8 { match self { Self::Belt | Self::Splitter | Self::Merger => 1, Self::Painter | Self::Assembler => 2, Self::Press => 4 } }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundryPart {
    pub k: FoundryKind,
    pub x: i32,
    pub y: i32,
    pub d: u8,
    #[serde(default)] pub i: u8,
    #[serde(default)] pub c: u8,
}
#[derive(Debug, Clone, Deserialize)]
pub struct FoundrySource { pub x: i32, pub y: i32, pub d: u8, pub item: FoundryItem, pub every: u32, pub offset: u32 }
#[derive(Debug, Clone, Deserialize)]
pub struct FoundryDock { pub x: i32, pub y: i32, pub d: u8 }

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct FoundryPuzzle {
    pub w: i32,
    pub h: i32,
    pub level: u8,
    pub sources: Vec<FoundrySource>,
    pub dock: FoundryDock,
    pub target: FoundryItem,
    pub need: u32,
    pub limit: u32,
    pub obstacles: Vec<[i32; 2]>,
    pub par_cost: i32,
    pub par_cycles: i32,
    pub par_seconds: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FCell { Empty, Wall, Source(usize), Dock, Part(usize) }
#[derive(Clone, Copy)]
struct FSlot { item: FoundryItem, wait: u8 }
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FStatus { Running, Shipped(u32), Rejected(u32), TimedOut }

pub struct FoundrySim {
    w: i32, h: i32, cells: Vec<FCell>, parts: Vec<FoundryPart>, sources: Vec<FoundrySource>,
    dock: FoundryDock, target: FoundryItem, need: u32, limit: u32,
    slots: Vec<Option<FSlot>>, prefer: Vec<u8>, turn: Vec<u8>, bins: Vec<[Option<FSlot>; 2]>,
    pub tick: u32, pub shipped: u32, pub status: FStatus,
}

impl FoundrySim {
    fn new(puz: &FoundryPuzzle, parts: &[FoundryPart]) -> Result<Self, String> {
        let (w, h) = (puz.w, puz.h);
        let mut cells = vec![FCell::Empty; (w * h) as usize];
        let at = |x: i32, y: i32| (x >= 0 && y >= 0 && x < w && y < h).then(|| (y * w + x) as usize);
        for &[x, y] in &puz.obstacles { if let Some(i) = at(x, y) { cells[i] = FCell::Wall; } }
        for (s, src) in puz.sources.iter().enumerate() { if let Some(i) = at(src.x, src.y) { cells[i] = FCell::Source(s); } }
        if let Some(i) = at(puz.dock.x, puz.dock.y) { cells[i] = FCell::Dock; }
        for (n, part) in parts.iter().enumerate() {
            let idx = at(part.x, part.y).ok_or("Part off floor")?;
            if cells[idx] != FCell::Empty { return Err("Overlapping part".into()); }
            cells[idx] = FCell::Part(n);
        }
        let sz = cells.len();
        Ok(Self { w, h, cells, parts: parts.to_vec(), sources: puz.sources.clone(), dock: puz.dock.clone(), target: puz.target, need: puz.need, limit: puz.limit, slots: vec![None; sz], prefer: vec![0; sz], turn: vec![0; sz], bins: vec![[None; 2]; sz], tick: 0, shipped: 0, status: FStatus::Running })
    }
    pub fn done(&self) -> bool { self.status != FStatus::Running }
    fn neighbour(&self, idx: usize, d: u8) -> Option<usize> {
        let x = idx as i32 % self.w + F_DX[d as usize];
        let y = idx as i32 / self.w + F_DY[d as usize];
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| (y * self.w + x) as usize)
    }
    fn outputs(&self, idx: usize) -> Vec<u8> {
        match self.cells[idx] {
            FCell::Source(s) => vec![self.sources[s].d],
            FCell::Part(p) => {
                let part = &self.parts[p];
                if part.k == FoundryKind::Splitter {
                    let sides = [f_left(part.d), f_right(part.d)];
                    let first = self.prefer[idx] as usize;
                    vec![sides[first], sides[1 - first]]
                } else { vec![part.d] }
            }
            _ => Vec::new(),
        }
    }
    fn accepts(&self, idx: usize, m: u8) -> bool {
        match self.cells[idx] {
            FCell::Dock => m == self.dock.d,
            FCell::Part(p) => {
                let part = &self.parts[p];
                match part.k {
                    FoundryKind::Belt => m == part.i,
                    FoundryKind::Merger => m != f_back(part.d),
                    FoundryKind::Assembler => m == f_left(part.d) || m == f_right(part.d),
                    _ => m == part.d,
                }
            }
            _ => false,
        }
    }
    fn bin(&self, idx: usize, m: u8) -> Option<usize> {
        match self.cells[idx] {
            FCell::Part(p) if self.parts[p].k == FoundryKind::Assembler => Some(if m == f_right(self.parts[p].d) { 0 } else { 1 }),
            _ => None,
        }
    }
    fn step(&mut self) {
        if self.done() { return; }
        self.tick += 1;
        for slot in self.slots.iter_mut().flatten() { slot.wait = slot.wait.saturating_sub(1); }
        let t = self.tick - 1;
        for src in &self.sources {
            let idx = (src.y * self.w + src.x) as usize;
            if t >= src.offset && (t - src.offset) % src.every == 0 && self.slots[idx].is_none() {
                self.slots[idx] = Some(FSlot { item: src.item, wait: 0 });
            }
        }
        let sz = self.slots.len();
        for idx in 0..sz {
            if let [Some(a), Some(b)] = self.bins[idx] {
                if self.slots[idx].is_none() {
                    self.slots[idx] = Some(FSlot { item: f_assemble(a.item, b.item), wait: FoundryKind::Assembler.time() });
                    self.bins[idx] = [None, None];
                }
            }
        }
        let mut moved = vec![false; sz];
        let mut filled = vec![false; sz];
        let mut dock_taken = false;
        let mut rejected = false;
        loop {
            let mut reqs: Vec<(usize, usize, u8)> = Vec::new();
            for idx in 0..sz {
                if !matches!(self.slots[idx], Some(s) if !moved[idx] && s.wait == 0) { continue; }
                for m in self.outputs(idx) {
                    let Some(to) = self.neighbour(idx, m) else { continue; };
                    let free = if self.cells[to] == FCell::Dock { !dock_taken } else if let Some(b) = self.bin(to, m) { self.bins[to][b].is_none() } else { self.slots[to].is_none() && !filled[to] };
                    if free && self.accepts(to, m) { reqs.push((idx, to, m)); break; }
                }
            }
            if reqs.is_empty() { break; }
            let mut targets: Vec<usize> = reqs.iter().map(|r| r.1).collect();
            targets.sort_unstable();
            targets.dedup();
            for to in targets {
                let asking: Vec<&(usize, usize, u8)> = reqs.iter().filter(|r| r.1 == to).collect();
                let chosen = match self.cells[to] {
                    FCell::Part(p) if self.parts[p].k == FoundryKind::Merger => {
                        let d = self.parts[p].d;
                        let sides = [d, f_right(d), f_left(d)];
                        let first = self.turn[to] as usize;
                        let side = (0..3).map(|k| (first + k) % 3).find(|&s| asking.iter().any(|r| r.2 == sides[s])).unwrap_or(0);
                        self.turn[to] = ((side + 1) % 3) as u8;
                        **asking.iter().find(|r| r.2 == sides[side]).unwrap_or(&asking[0])
                    }
                    _ => *asking[0],
                };
                let (from, to, m) = chosen;
                let Some(mut slot) = self.slots[from].take() else { continue; };
                if let FCell::Part(p) = self.cells[from] {
                    if self.parts[p].k == FoundryKind::Splitter {
                        self.prefer[from] = if m == f_left(self.parts[p].d) { 1 } else { 0 };
                    }
                }
                if self.cells[to] == FCell::Dock {
                    dock_taken = true;
                    if slot.item == self.target { self.shipped += 1; } else { rejected = true; }
                    continue;
                }
                if let Some(b) = self.bin(to, m) { self.bins[to][b] = Some(slot); continue; }
                if let FCell::Part(p) = self.cells[to] {
                    let part = &self.parts[p];
                    match part.k {
                        FoundryKind::Press => slot.item.s = (slot.item.s + 1).min(3),
                        FoundryKind::Painter => slot.item.c = f_mix(slot.item.c, part.c),
                        _ => {}
                    }
                    slot.wait = part.k.time();
                    self.slots[to] = Some(slot);
                    moved[to] = true;
                    filled[to] = true;
                }
            }
        }
        self.status = if rejected { FStatus::Rejected(self.tick) } else if self.shipped >= self.need { FStatus::Shipped(self.tick) } else if self.tick >= self.limit { FStatus::TimedOut } else { FStatus::Running };
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FoundryTool { Belt, Press, Painter(u8), Splitter, Merger, Assembler, Erase }

pub struct FoundryState {
    pub puzzle: FoundryPuzzle,
    parts: Vec<FoundryPart>,
    tool: FoundryTool,
    dir: u8,
    pub running: bool,
    pub sim: Option<FoundrySim>,
    frame_acc: u32,
    pub shipped_cycles: Option<u32>,
    drag_last: Option<(i32, i32)>,
    hover_cell: Option<(i32, i32)>,
    started_at: std::time::Instant,
}

fn f_item_rgb(c: u8) -> [f32; 3] {
    // Exact warm industrial paint palette from foundry/palette.ts!
    match c {
        0 => hex_rgb("#b9bcc2"),
        1 => hex_rgb("#d8432c"),
        2 => hex_rgb("#f2b631"),
        3 => hex_rgb("#2f6ed6"),
        4 => hex_rgb("#f07a1c"),
        5 => hex_rgb("#3a9e4c"),
        6 => hex_rgb("#8a4fc8"),
        _ => hex_rgb("#7b4a2c"),
    }
}

fn f_item_name(it: FoundryItem) -> String {
    let col = match it.c { 0 => "Steel", 1 => "Red", 2 => "Yellow", 3 => "Blue", 4 => "Orange", 5 => "Green", 6 => "Purple", _ => "Rusty" };
    let shp = match it.s { 0 => "Ingot", 1 => "Plate", 2 => "Gear", 4 => "Bracket", 5 => "Motor", _ => "Scrap" };
    format!("{col} {shp}")
}

impl FoundryState {
    pub fn new(puzzle: FoundryPuzzle) -> Self {
        Self { puzzle, parts: Vec::new(), tool: FoundryTool::Belt, dir: 0, running: false, sim: None, frame_acc: 0, shipped_cycles: None, drag_last: None, hover_cell: None, started_at: std::time::Instant::now() }
    }

    fn camera(&self, cw: u32, ch: u32) -> Camera3D {
        let span = self.puzzle.w.max(self.puzzle.h) as f32;
        Camera3D::look_at(
            Vec3::new(0.0, span * 1.88, span * 0.86),
            Vec3::new(0.0, 0.0, 0.1),
            Vec3::new(0.0, 1.0, 0.0),
            34.0,
            cw,
            ch,
        )
    }

    fn tile_world(&self, gx: i32, gy: i32, y: f32) -> Vec3 {
        let hx = (self.puzzle.w as f32 - 1.0) * 0.5;
        let hz = (self.puzzle.h as f32 - 1.0) * 0.5;
        Vec3::new(gx as f32 - hx, y, gy as f32 - hz)
    }

    fn pick_cell(&self, sx: f32, sy: f32, cw: u32, ch: u32) -> Option<(i32, i32)> {
        let cam = self.camera(cw, ch);
        let hit = cam.ray_plane_y(sx, sy, cw as f32, ch as f32, 0.05)?;
        let hx = (self.puzzle.w as f32 - 1.0) * 0.5;
        let hz = (self.puzzle.h as f32 - 1.0) * 0.5;
        let gx = (hit.x + hx).round() as i32;
        let gy = (hit.z + hz).round() as i32;
        if gx >= 0 && gy >= 0 && gx < self.puzzle.w && gy < self.puzzle.h { Some((gx, gy)) } else { None }
    }

    fn is_fixed(&self, x: i32, y: i32) -> bool {
        (self.puzzle.dock.x == x && self.puzzle.dock.y == y)
            || self.puzzle.sources.iter().any(|s| s.x == x && s.y == y)
            || self.puzzle.obstacles.iter().any(|o| o[0] == x && o[1] == y)
    }

    fn place_at(&mut self, x: i32, y: i32, prev: Option<(i32, i32)>) -> bool {
        if x < 0 || y < 0 || x >= self.puzzle.w || y >= self.puzzle.h || self.is_fixed(x, y) { return false; }
        self.running = false;
        self.sim = None;
        self.shipped_cycles = None;
        if self.tool == FoundryTool::Erase {
            let before = self.parts.len();
            self.parts.retain(|p| !(p.x == x && p.y == y));
            return self.parts.len() != before;
        }
        let (k, paint) = match self.tool {
            FoundryTool::Belt => (FoundryKind::Belt, 0),
            FoundryTool::Press => (FoundryKind::Press, 0),
            FoundryTool::Painter(c) => (FoundryKind::Painter, c),
            FoundryTool::Splitter => (FoundryKind::Splitter, 0),
            FoundryTool::Merger => (FoundryKind::Merger, 0),
            FoundryTool::Assembler => (FoundryKind::Assembler, 0),
            FoundryTool::Erase => unreachable!(),
        };
        let mut dir = self.dir;
        let mut inp = self.dir;
        if let (FoundryTool::Belt, Some((px, py))) = (self.tool, prev) {
            let d_opt = match (x - px, y - py) { (1, 0) => Some(0u8), (0, 1) => Some(1u8), (-1, 0) => Some(2u8), (0, -1) => Some(3u8), _ => None };
            if let Some(md) = d_opt {
                dir = md; inp = md; self.dir = md;
                if let Some(prev_part) = self.parts.iter_mut().find(|p| p.x == px && p.y == py) {
                    if prev_part.k == FoundryKind::Belt && prev_part.i != f_back(md) { prev_part.d = md; }
                }
            }
        }
        if let Some(existing) = self.parts.iter_mut().find(|p| p.x == x && p.y == y) {
            if prev.is_none() && existing.k == k && existing.c == paint {
                existing.d = (existing.d + 1) % 4;
                if existing.k == FoundryKind::Belt { existing.i = existing.d; }
                return true;
            }
            existing.k = k; existing.d = dir; existing.i = if k == FoundryKind::Belt { inp } else { 0 }; existing.c = paint;
        } else {
            self.parts.push(FoundryPart { k, x, y, d: dir, i: if k == FoundryKind::Belt { inp } else { 0 }, c: paint });
        }
        true
    }

    pub fn on_pointer(&mut self, kind: PointerEventKind, x: f32, y: f32, cw: u32, ch: u32) -> bool {
        let cell = self.pick_cell(x, y, cw, ch);
        match kind {
            PointerEventKind::Down => {
                self.hover_cell = cell;
                if let Some((gx, gy)) = cell {
                    let ok = self.place_at(gx, gy, None);
                    self.drag_last = Some((gx, gy));
                    return ok;
                }
                false
            }
            PointerEventKind::Move => {
                if let (Some(last), Some((gx, gy))) = (self.drag_last, cell) {
                    self.hover_cell = cell;
                    if last != (gx, gy) {
                        let ok = self.place_at(gx, gy, Some(last));
                        self.drag_last = Some((gx, gy));
                        return ok;
                    }
                    return false;
                }
                if self.hover_cell != cell {
                    self.hover_cell = cell;
                    return true;
                }
                false
            }
            PointerEventKind::Up => { self.drag_last = None; false }
        }
    }

    pub fn on_key(&mut self, key: &str) -> bool {
        match key {
            "r" => { self.dir = (self.dir + 1) % 4; true }
            "space" => self.on_tool("run"),
            _ => false,
        }
    }

    pub fn on_tool(&mut self, id: &str) -> bool {
        match id {
            "belt" => self.tool = FoundryTool::Belt,
            "press" => self.tool = FoundryTool::Press,
            "paint_r" => self.tool = FoundryTool::Painter(1),
            "paint_y" => self.tool = FoundryTool::Painter(2),
            "paint_b" => self.tool = FoundryTool::Painter(3),
            "split" => self.tool = FoundryTool::Splitter,
            "merge" => self.tool = FoundryTool::Merger,
            "assem" => self.tool = FoundryTool::Assembler,
            "erase" => self.tool = FoundryTool::Erase,
            "rot" => self.dir = (self.dir + 1) % 4,
            "run" => {
                if self.running { self.running = false; } else if let Ok(sim) = FoundrySim::new(&self.puzzle, &self.parts) {
                    self.sim = Some(sim); self.running = true; self.frame_acc = 0; self.shipped_cycles = None;
                }
            }
            "clear" => { self.parts.clear(); self.sim = None; self.running = false; self.shipped_cycles = None; }
            _ => return false,
        }
        true
    }

    pub fn tick_frame(&mut self) -> bool {
        if !self.running { return false; }
        self.frame_acc += 1;
        if self.frame_acc % 4 != 0 { return false; }
        if let Some(sim) = self.sim.as_mut() {
            sim.step();
            if let FStatus::Shipped(cyc) = sim.status { self.shipped_cycles = Some(cyc); self.running = false; } else if sim.done() { self.running = false; }
            return true;
        }
        false
    }

    pub fn tools(&self) -> Vec<ToolButton> {
        let dir_arrow = ["→", "↓", "←", "↑"][self.dir as usize % 4];
        vec![
            ToolButton { id: "run".into(), label: if self.running { "Stop Sim".into() } else { "▶ Run".into() }, active: self.running },
            ToolButton { id: "rot".into(), label: format!("Dir {dir_arrow} (R)"), active: false },
            ToolButton { id: "belt".into(), label: "Belt $1".into(), active: self.tool == FoundryTool::Belt },
            ToolButton { id: "press".into(), label: "Press $8".into(), active: self.tool == FoundryTool::Press },
            ToolButton { id: "paint_r".into(), label: "Red $5".into(), active: self.tool == FoundryTool::Painter(1) },
            ToolButton { id: "paint_y".into(), label: "Yel $5".into(), active: self.tool == FoundryTool::Painter(2) },
            ToolButton { id: "paint_b".into(), label: "Blu $5".into(), active: self.tool == FoundryTool::Painter(3) },
            ToolButton { id: "split".into(), label: "Split $3".into(), active: self.tool == FoundryTool::Splitter },
            ToolButton { id: "merge".into(), label: "Merge $3".into(), active: self.tool == FoundryTool::Merger },
            ToolButton { id: "assem".into(), label: "Assem $6".into(), active: self.tool == FoundryTool::Assembler },
            ToolButton { id: "erase".into(), label: "Erase".into(), active: self.tool == FoundryTool::Erase },
            ToolButton { id: "clear".into(), label: "Clear".into(), active: false },
        ]
    }

    pub fn status_line(&self) -> String {
        let cost: i32 = self.parts.iter().map(|p| p.k.price()).sum();
        let tgt = f_item_name(self.puzzle.target);
        if let Some(cyc) = self.shipped_cycles {
            return format!("ORDER SHIPPED! {} x {tgt} in {cyc} cycles · Cost ${cost} (par ${}) — click Submit Play!", self.puzzle.need, self.puzzle.par_cost);
        }
        if let Some(sim) = &self.sim {
            return match sim.status {
                FStatus::Rejected(c) => format!("Dock refused wrong item on cycle {c}! Need {} x {tgt} · Cost ${cost}", self.puzzle.need),
                FStatus::TimedOut => format!("Timed out at cycle {} ({}/{} shipped) · Cost ${cost}", self.puzzle.limit, sim.shipped, self.puzzle.need),
                _ => format!("Cycle {}/{} · Shipped {}/{} {tgt} · Cost ${cost}", sim.tick, self.puzzle.limit, sim.shipped, self.puzzle.need),
            };
        }
        format!("Order: {} x {tgt} within {} cycles · Cost ${cost} (par ${}) · Click/drag concrete floor to build", self.puzzle.need, self.puzzle.limit, self.puzzle.par_cost)
    }

    pub fn build_play_json(&self) -> Option<Value> {
        self.shipped_cycles?;
        let elapsed_ms = self.started_at.elapsed().as_millis().max(4500) as i64;
        Some(json!({ "parts": self.parts, "elapsed_ms": elapsed_ms }))
    }

    pub fn render(&self, cw: u32, ch: u32) -> Vec<u8> {
        let mut sc = Scene3D::new(cw, ch);
        // Exact warm sunlit workshop atmosphere from foundry/scene.ts!
        sc.fill_sky(
            hex_rgb("#2b180e"),
            hex_rgb("#3e2313"),
            hex_rgb("#4a2915"),
            hex_rgb("#381f10"),
            0.22,
        );
        sc.sun_dir = Vec3::new(0.25, 0.92, 0.28).norm();
        sc.sun_color = hex_rgb("#ffe9c4");
        sc.hemi_sky = hex_rgb("#e5c8a2");
        sc.hemi_ground = hex_rgb("#4a3322");
        sc.fog_color = hex_rgb("#3e2313");
        sc.fog_near = 24.0;
        sc.fog_far = 56.0;

        let cam = self.camera(cw, ch);
        let hx = self.puzzle.w as f32 * 0.5;
        let hz = self.puzzle.h as f32 * 0.5;

        // Surrounding dark warm-amber warehouse apron + scattered wooden crates
        sc.quad_lit(
            &cam,
            Vec3::new(-16.0, -0.32, -16.0),
            Vec3::new(16.0, -0.32, -16.0),
            Vec3::new(16.0, -0.32, 16.0),
            Vec3::new(-16.0, -0.32, 16.0),
            hex_rgb("#4a2a14"),
            1.0,
            false,
        );
        for &(cx, cz, s) in &[(-hx - 1.4, -hz - 0.5, 0.42), (hx + 1.1, -hz + 0.3, 0.36), (hx + 1.3, 1.2, 0.45)] {
            sc.box_lit(&cam, Vec3::new(cx, -0.05, cz), Vec3::new(s, s * 0.85, s), hex_rgb("#8c5e34"), hex_rgb("#b8824c"), 1.0);
        }

        // Iconic yellow-and-black hazard stripe curb all around the factory pad (foundry/scene.ts!)
        let curb_w = 0.24f32;
        let segs_x = (self.puzzle.w * 2).max(2);
        for i in 0..segs_x {
            let x = -hx - curb_w + (i as f32 + 0.5) * ((hx * 2.0 + curb_w * 2.0) / segs_x as f32);
            let col = if i % 2 == 0 { hex_rgb("#f2b631") } else { hex_rgb("#1c1917") };
            let seg_hw = (hx + curb_w) / segs_x as f32;
            sc.box_lit(&cam, Vec3::new(x, -0.02, -hz - curb_w * 0.5), Vec3::new(seg_hw, 0.14, curb_w * 0.5), col, col, 1.0);
            sc.box_lit(&cam, Vec3::new(x, -0.02, hz + curb_w * 0.5), Vec3::new(seg_hw, 0.14, curb_w * 0.5), col, col, 1.0);
        }
        let segs_z = (self.puzzle.h * 2).max(2);
        for i in 0..segs_z {
            let z = -hz + (i as f32 + 0.5) * ((hz * 2.0) / segs_z as f32);
            let col = if i % 2 == 0 { hex_rgb("#f2b631") } else { hex_rgb("#1c1917") };
            let seg_hz = hz / segs_z as f32;
            sc.box_lit(&cam, Vec3::new(-hx - curb_w * 0.5, -0.02, z), Vec3::new(curb_w * 0.5, 0.14, seg_hz), col, col, 1.0);
            sc.box_lit(&cam, Vec3::new(hx + curb_w * 0.5, -0.02, z), Vec3::new(curb_w * 0.5, 0.14, seg_hz), col, col, 1.0);
        }

        // Bright sunlit sandstone-concrete workshop floor tiles (`#ba9c7a` / `#ae906e`!)
        for gy in 0..self.puzzle.h {
            for gx in 0..self.puzzle.w {
                let c = self.tile_world(gx, gy, 0.0);
                let hov = self.hover_cell == Some((gx, gy));
                let col = if hov {
                    hex_rgb("#d6b992")
                } else if (gx + gy) % 2 == 0 {
                    hex_rgb("#ba9c7a")
                } else {
                    hex_rgb("#b09270")
                };
                sc.box_lit(&cam, c, Vec3::new(0.47, 0.04, 0.47), hex_rgb("#5a4634"), col, 1.0);
            }
        }

        // Heavy steel structural obstacle pillars
        for &[x, y] in &self.puzzle.obstacles {
            let c = self.tile_world(x, y, 0.44);
            sc.box_lit(&cam, c, Vec3::new(0.42, 0.42, 0.42), hex_rgb("#3d3f45"), hex_rgb("#5e636e"), 1.0);
        }

        // Glowing Furnace Source Chutes
        for s in &self.puzzle.sources {
            let c = self.tile_world(s.x, s.y, 0.38);
            sc.box_lit(&cam, c, Vec3::new(0.42, 0.34, 0.42), hex_rgb("#9a5218"), hex_rgb("#f2b631"), 1.0);
            sc.glow_3d(&cam, Vec3::new(c.x, 0.65, c.z), 0.7, hex_rgb("#ffb347"), 0.55);
            let out = Vec3::new(c.x + F_DX[s.d as usize % 4] as f32 * 0.48, 0.28, c.z + F_DY[s.d as usize % 4] as f32 * 0.48);
            sc.beam_3d(&cam, Vec3::new(c.x, 0.28, c.z), out, 4.0, hex_rgb("#ffb347"), true, 0.9);
        }

        // Hazard-Striped Emerald Shipping Dock
        {
            let dk = &self.puzzle.dock;
            let c = self.tile_world(dk.x, dk.y, 0.36);
            sc.box_lit(&cam, c, Vec3::new(0.44, 0.32, 0.44), hex_rgb("#216e3c"), hex_rgb("#7cf29a"), 1.0);
            sc.box_lit(&cam, Vec3::new(c.x, 0.72, c.z), Vec3::new(0.24, 0.12, 0.24), f_item_rgb(self.puzzle.target.c), f_item_rgb(self.puzzle.target.c), 1.0);
            sc.glow_3d(&cam, Vec3::new(c.x, 0.55, c.z), 0.8, hex_rgb("#7cf29a"), 0.45);
        }

        // Placed 3D Conveyor Belts & Industrial Machines
        for p in &self.parts {
            let c = self.tile_world(p.x, p.y, 0.14);
            let dx = F_DX[p.d as usize % 4] as f32 * 0.38;
            let dz = F_DY[p.d as usize % 4] as f32 * 0.38;
            match p.k {
                FoundryKind::Belt => {
                    sc.box_lit(&cam, c, Vec3::new(0.44, 0.10, 0.44), hex_rgb("#3d3f45"), hex_rgb("#2a2420"), 1.0);
                    sc.beam_3d(&cam, Vec3::new(c.x - dx * 0.5, 0.28, c.z - dz * 0.5), Vec3::new(c.x + dx, 0.28, c.z + dz), 3.0, hex_rgb("#c7b49b"), false, 0.95);
                }
                FoundryKind::Press => {
                    sc.box_lit(&cam, Vec3::new(c.x, 0.42, c.z), Vec3::new(0.42, 0.38, 0.42), hex_rgb("#5b3a96"), hex_rgb("#8a63d2"), 1.0);
                    sc.cylinder_lit(&cam, Vec3::new(c.x, 0.78, c.z), 0.18, 0.28, 8, hex_rgb("#8a8f98"), hex_rgb("#f2b631"));
                }
                FoundryKind::Painter => {
                    let pcol = f_item_rgb(p.c);
                    sc.box_lit(&cam, Vec3::new(c.x, 0.34, c.z), Vec3::new(0.42, 0.30, 0.42), hex_rgb("#3d3f45"), pcol, 1.0);
                    sc.cylinder_lit(&cam, Vec3::new(c.x, 0.64, c.z), 0.16, 0.24, 8, pcol, pcol);
                }
                FoundryKind::Splitter | FoundryKind::Merger => {
                    let top = if p.k == FoundryKind::Splitter { hex_rgb("#2294b0") } else { hex_rgb("#2f6ed6") };
                    sc.box_lit(&cam, Vec3::new(c.x, 0.26, c.z), Vec3::new(0.43, 0.22, 0.43), hex_rgb("#3d3f45"), top, 1.0);
                }
                FoundryKind::Assembler => {
                    sc.box_lit(&cam, Vec3::new(c.x, 0.38, c.z), Vec3::new(0.44, 0.34, 0.44), hex_rgb("#b0681e"), hex_rgb("#f09a36"), 1.0);
                }
            }
            sc.beam_3d(&cam, Vec3::new(c.x, 0.32, c.z), Vec3::new(c.x + dx, 0.32, c.z + dz), 2.8, hex_rgb("#ffb347"), true, 0.85);
        }

        // Animated 3D Items Gliding Across the Factory Floor!
        if let Some(sim) = &self.sim {
            for (idx, slot_opt) in sim.slots.iter().enumerate() {
                if let Some(slot) = slot_opt {
                    let gx = idx as i32 % self.puzzle.w;
                    let gy = idx as i32 / self.puzzle.w;
                    let pos = self.tile_world(gx, gy, 0.38);
                    let col = f_item_rgb(slot.item.c);
                    match slot.item.s {
                        0 => sc.box_lit(&cam, pos, Vec3::new(0.24, 0.12, 0.14), col, mix3(col, [1.0, 1.0, 1.0], 0.18), 1.0),
                        1 => sc.box_lit(&cam, pos, Vec3::new(0.24, 0.08, 0.24), col, mix3(col, [1.0, 1.0, 1.0], 0.22), 1.0),
                        2 => sc.cylinder_lit(&cam, Vec3::new(pos.x, pos.y - 0.1, pos.z), 0.22, 0.18, 8, col, mix3(col, [1.0, 1.0, 1.0], 0.25)),
                        _ => sc.octahedron_lit(&cam, pos, 0.24, 0.24, 0.24, col, false),
                    }
                }
            }
        }

        let cost: i32 = self.parts.iter().map(|p| p.k.price()).sum();
        let hdr = format!("ORDER: {}X {}   COST: ${}   LIMIT: {}C", self.puzzle.need, f_item_name(self.puzzle.target), cost, self.puzzle.limit);
        sc.rect_2d(12, 10, (hdr.len() as i32 * 6 + 16).min(cw as i32 - 24), 20, [20, 14, 10, 185]);
        sc.text_2d(18, 16, &hdr, 1, [255, 226, 178, 255]);

        sc.px
    }
}
