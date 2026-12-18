//! 5v5 Crown Train (Payload) mode:
//! - Symmetrical tug-of-war Payload through 2 Checkpoint Gates per side + enemy Station Core (15–20 min target).
//! - Level 6 start, 1,600g, and free Payload Boots (+65% out-of-combat sprint toward the Train, no portals).
//! - Pure 5v5 champion brawl (no lane minion waves); steady passive + escort gold/XP drip + Warmth healing aura.
//! - 1 contested high-ground objective ("Summit Overlook Beacon") granting Steam Overdrive (+35% Train speed,
//!   +50% Siege Ram damage, escort shields, and team gold/XP).
//! - 18:00 regulation clock + 5.0s Overtime ("Last Stand") while the trailing team contests or pushes the Train.
use super::*;

pub const TRAIN_ESCORT_RADIUS: f32 = 9.0;
pub const TRAIN_BASE_SPEED: f32 = 1.20;
pub const TRAIN_SPEED_SCALE: [f32; 5] = [1.00, 1.15, 1.26, 1.34, 1.40];
pub const TRAIN_DOWNHILL_BONUS: f32 = 0.50;
pub const TRAIN_OVERDRIVE_SPEED: f32 = 0.35;
pub const TRAIN_OVERDRIVE_RAM: f32 = 0.50;
pub const TRAIN_OVERDRIVE_SECONDS: f32 = 35.0;
pub const TRAIN_LATE_STEAM_START: f32 = 10.0 * 60.0;
pub const TRAIN_LATE_STEAM_PER_MIN: f32 = 0.06;

/// Payload Boots passive: +65% movement speed when out of combat (>= 3.0s) and running toward the Train.
pub const TRAIN_BOOTS_SPRINT: f32 = 0.65;
pub const TRAIN_BOOTS_COMBAT_DELAY: f32 = 3.0;

pub const TRAIN_CANNON_RANGE: f32 = 14.5;
pub const TRAIN_CANNON_RELOAD: f32 = 1.05;
pub const TRAIN_LEADER_FIRE_RATE_BONUS: f32 = 0.15;
pub const TRAIN_LEADER_AURA_RANGE: f32 = 14.0;
pub const TRAIN_CANNON_CHAMP_DMG: f32 = 84.0;
pub const TRAIN_CANNON_GATE_DMG: f32 = 110.0;

pub const TRAIN_SIEGE_RAM_REACH: f32 = 9.5;
pub const TRAIN_SIEGE_RAM_INTERVAL: f32 = 1.0;
pub const TRAIN_SIEGE_RAM_DMG: f32 = 340.0;
pub const TRAIN_CROWN_RAM_DMG: f32 = 420.0;
pub const TRAIN_GATE_BACKDOOR_SHARE: f32 = 0.20;
/// Champions deal 40% normal structure damage on Crown Train so the Train's Siege Ram drives sieges.
pub const TRAIN_CHAMP_STRUCT_SHARE: f32 = 0.40;
/// Brief steam-venting pause after shattering a Checkpoint Gate so defenders can regroup.
pub const TRAIN_CHECKPOINT_PAUSE: f32 = 6.0;

/// Checkpoint Break Burst awarded teamwide whenever a Checkpoint Gate falls.
pub const TRAIN_CHECKPOINT_GOLD: u16 = 250;
pub const TRAIN_CHECKPOINT_HEAL_SHARE: f32 = 0.25;

/// Escort Warmth Aura on the Train (doubles out of combat >= 3.0s).
pub const TRAIN_WARMTH_HP_SHARE: f32 = 0.010;
pub const TRAIN_WARMTH_MANA_SHARE: f32 = 0.018;

/// Steady 1s passive + escort XP & gold drip (pure 5v5 brawl, no minion waves).
/// Tuned so Lv 6 -> Lv 18 spans the full 15–20 minute match alongside takedown/objective XP.
pub const TRAIN_PASSIVE_XP_PER_SEC: u16 = 2;
pub const TRAIN_ESCORT_XP_PER_SEC: u16 = 1;
pub const TRAIN_ESCORT_GOLD_PER_SEC: u16 = 4;

pub const TRAIN_LEADER_BOUNTY_GOLD: u16 = 150;
pub const TRAIN_LEADER_BOUNTY_XP: u16 = 120;
pub const TRAIN_RECLAIM_BOUNTY_GOLD: u16 = 100;
pub const TRAIN_RECLAIM_BOUNTY_XP: u16 = 90;

/// Single contested high-ground objective ("Summit Overlook Beacon").
pub const TRAIN_BEACON_RADIUS: f32 = 4.8;
pub const TRAIN_BEACON_FIRST: f32 = 90.0;
pub const TRAIN_BEACON_CAPTURE: f32 = 3.0;
pub const TRAIN_BEACON_RESPAWN: f32 = 90.0;
pub const TRAIN_BEACON_GOLD: u16 = 200;
pub const TRAIN_BEACON_XP: u16 = 160;

/// 5.0s Overtime ("Last Stand") fuse after the 18:00 regulation clock expires.
pub const TRAIN_OVERTIME_FUSE: f32 = 5.0;

/// Retained for protocol/command compatibility (unused in redesigned Payload mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldGadgetKind {
    SiegeBomb,
    FrostMine,
    JetFlare,
    AegisWard,
    QuartermasterVoucher,
}

impl FieldGadgetKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::SiegeBomb => "siege_bomb",
            Self::FrostMine => "frost_mine",
            Self::JetFlare => "jet_flare",
            Self::AegisWard => "aegis_ward",
            Self::QuartermasterVoucher => "voucher",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::SiegeBomb => "Siege Bomb",
            Self::FrostMine => "Frost Mine",
            Self::JetFlare => "Jet Flare",
            Self::AegisWard => "Aegis Ward",
            Self::QuartermasterVoucher => "Quartermaster Voucher",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeaconPhase {
    Locked,
    Ready,
    Active,
    Respawning,
}

impl BeaconPhase {
    pub fn code(self) -> &'static str {
        match self {
            Self::Locked => "locked",
            Self::Ready => "ready",
            Self::Active => "active",
            Self::Respawning => "respawning",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SummitBeacon {
    pub x: f32,
    pub z: f32,
    pub phase: BeaconPhase,
    pub owner: Option<u8>,
    pub capturing_team: Option<u8>,
    pub capturing_seat: Option<u8>,
    pub capture_progress: f32,
    pub timer: f32,
}

impl Default for SummitBeacon {
    fn default() -> Self {
        Self {
            x: TRAIN_BEACON_POS.0,
            z: TRAIN_BEACON_POS.1,
            phase: BeaconPhase::Locked,
            owner: None,
            capturing_team: None,
            capturing_seat: None,
            capture_progress: 0.0,
            timer: TRAIN_BEACON_FIRST,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CrownTrainState {
    /// Track parameter `s ∈ [-1.0, +1.0]` (`-1.0` Blue Crown Station, `0.0` Summit Crossing, `+1.0` Red Crown Station).
    pub s: f32,
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    /// Current team controlling the Train's roof cannon & banner (`Some(0)` Blue, `Some(1)` Red).
    pub owner: Option<u8>,
    /// Champion seat currently crowned as Train Leader ("Conductor").
    pub leader_seat: Option<u8>,
    pub contested: bool,
    pub escort_counts: [u8; 2],
    pub push_speed: f32,
    pub downhill: bool,
    pub sieging_gate: Option<usize>,
    pub sieging_crown: Option<u8>,
    pub cannon_cd: f32,
    pub cannon_target_seat: Option<u8>,
    pub cannon_aim_yaw: f32,
    pub cannon_fire_flash: f32,
    pub ram_cd: f32,
    pub overdrive: [f32; 2],
    pub overdrive_shield_cd: f32,
    pub xp_tick: f32,
    /// Deep push reclaim bounty armed for `[blue_sector, red_sector]`.
    pub reclaim_armed: [bool; 2],
    /// Per-team cooldown preventing repeated Track Reclaim Bounty payouts.
    pub reclaim_cd: [f32; 2],
    /// Single contested high-ground objective ("Summit Overlook Beacon").
    pub beacon: SummitBeacon,
    /// Per-roster flag indicating active +65% Payload Boots Sprint toward the Train.
    pub payload_sprint: [bool; 16],
    /// 18:00 regulation expired and trailing team is keeping Last Stand Overtime alive.
    pub overtime: bool,
    pub overtime_left: f32,
    /// Brief steam-venting pause after shattering a Checkpoint Gate.
    pub gate_pause: f32,
}

impl Default for CrownTrainState {
    fn default() -> Self {
        let (x, z) = train_rail_point(0.0);
        let (tx, tz) = train_rail_tangent(0.0);
        Self {
            s: 0.0,
            x,
            z,
            yaw: tx.atan2(tz),
            owner: None,
            leader_seat: None,
            contested: false,
            escort_counts: [0, 0],
            push_speed: 0.0,
            downhill: false,
            sieging_gate: None,
            sieging_crown: None,
            cannon_cd: 0.5,
            cannon_target_seat: None,
            cannon_aim_yaw: tx.atan2(tz),
            cannon_fire_flash: 0.0,
            ram_cd: 0.5,
            overdrive: [0.0, 0.0],
            overdrive_shield_cd: 0.0,
            xp_tick: 1.0,
            reclaim_armed: [false, false],
            reclaim_cd: [0.0, 0.0],
            beacon: SummitBeacon::default(),
            payload_sprint: [false; 16],
            overtime: false,
            overtime_left: TRAIN_OVERTIME_FUSE,
            gate_pause: 0.0,
        }
    }
}

impl PetArena {
    pub fn is_crown_train(&self) -> bool {
        !self.short && self.map == MapKind::CrownTrain
    }

    pub(super) fn train_late_steam_scale(&self) -> f32 {
        let elapsed = (self.time - DRAFT).max(0.0);
        if elapsed <= TRAIN_LATE_STEAM_START {
            1.0
        } else {
            1.0 + ((elapsed - TRAIN_LATE_STEAM_START) / 60.0) * TRAIN_LATE_STEAM_PER_MIN
        }
    }

    /// True when the Crown Train is parked within Siege Ram range of tower `index`.
    pub(super) fn train_sieging_tower(&self, index: usize) -> bool {
        if !self.is_crown_train() {
            return false;
        }
        let Some(tower) = self.towers.get(index) else { return false };
        if tower.hp <= 0.0 {
            return false;
        }
        (self.train.x - tower.x).hypot(self.train.z - tower.z) <= TRAIN_SIEGE_RAM_REACH
    }

    /// True when the Crown Train is docked at enemy `target_team`'s Crown Station.
    pub(super) fn train_sieging_crown(&self, target_team: usize) -> bool {
        if !self.is_crown_train() {
            return false;
        }
        let crown = self.layout().crowns[target_team.min(1)];
        (self.train.x - crown.0).hypot(self.train.z - crown.1) <= TRAIN_SIEGE_RAM_REACH + 1.5
    }

    /// Flip Train allegiance & Leader when a champion strikes an enemy Gate/Crown.
    pub(super) fn on_train_gate_hit(
        &mut self,
        attacking_team: u8,
        attacker_seat: Option<u8>,
        events: &mut Vec<Value>,
    ) {
        if !self.is_crown_train() || self.time < DRAFT {
            return;
        }
        let prev_owner = self.train.owner;
        let prev_leader = self.train.leader_seat;
        self.train.owner = Some(attacking_team);
        if let Some(seat) = attacker_seat {
            self.train.leader_seat = Some(seat);
        } else if prev_owner != Some(attacking_team) {
            self.train.leader_seat = None;
        }
        if prev_owner != self.train.owner || prev_leader != self.train.leader_seat {
            events.push(json!({
                "kind": "crowntrain_owner",
                "team": attacking_team,
                "leader_seat": self.train.leader_seat,
                "wave_flip": attacker_seat.is_none(),
                "x": self.train.x,
                "z": self.train.z,
            }));
        }
    }

    /// Award Train Leader Bounty when the current Conductor is knocked out by an enemy.
    pub(super) fn on_train_champion_ko(
        &mut self,
        victim_index: usize,
        killer: Option<usize>,
        events: &mut Vec<Value>,
    ) {
        if !self.is_crown_train() {
            return;
        }
        let victim_seat = self.players[victim_index].seat;
        if self.train.leader_seat == Some(victim_seat) {
            self.train.leader_seat = None;
            if let Some(from) = killer {
                self.players[from].earn(TRAIN_LEADER_BOUNTY_GOLD);
                self.gain_takedown_xp(from, TRAIN_LEADER_BOUNTY_XP, events);
                events.push(json!({
                    "kind": "crowntrain_leader_bounty",
                    "seat": self.players[from].seat,
                    "victim": victim_seat,
                    "gold": TRAIN_LEADER_BOUNTY_GOLD,
                    "xp": TRAIN_LEADER_BOUNTY_XP,
                    "x": self.players[victim_index].runner.x,
                    "z": self.players[victim_index].runner.z,
                }));
            }
        }
    }

    /// Interrupt Summit Overlook Beacon capture when the capturing champion takes damage.
    pub(super) fn on_train_champion_damaged(&mut self, victim_index: usize) {
        if !self.is_crown_train() {
            return;
        }
        let seat = self.players[victim_index].seat;
        if self.train.beacon.capturing_seat == Some(seat) {
            self.train.beacon.capture_progress = 0.0;
            self.train.beacon.capturing_seat = None;
            self.train.beacon.capturing_team = None;
        }
    }

    /// Retained no-op stubs so legacy pet-damage hooks compile cleanly.
    pub(super) fn on_courier_hit(&mut self, _minion_id: u32) {}

    pub(super) fn on_courier_killed(
        &mut self,
        _minion_id: u32,
        _kind: PetKind,
        _pos: (f32, f32),
        _killer: usize,
        _events: &mut Vec<Value>,
    ) {
    }

    /// Field gadgets are retired in the streamlined Payload redesign.
    pub(super) fn use_field_gadget(
        &mut self,
        _index: usize,
        _tx: f32,
        _tz: f32,
        _events: &mut Vec<Value>,
    ) -> bool {
        false
    }

    /// Leading team for 18:00 regulation / Overtime ("Last Stand") checks.
    /// Returns `Some(0)` if Blue leads, `Some(1)` if Red leads, or `None` if dead even.
    pub(super) fn train_leading_team(&self) -> Option<u8> {
        match self.crown_hp[0].total_cmp(&self.crown_hp[1]) {
            std::cmp::Ordering::Greater => return Some(0),
            std::cmp::Ordering::Less => return Some(1),
            std::cmp::Ordering::Equal => {}
        }
        let gate_hp = [0u8, 1].map(|team| {
            self.towers
                .iter()
                .filter(|t| t.team == team)
                .map(|t| t.hp.max(0.0))
                .sum::<f32>()
        });
        match gate_hp[0].total_cmp(&gate_hp[1]) {
            std::cmp::Ordering::Greater => return Some(0),
            std::cmp::Ordering::Less => return Some(1),
            std::cmp::Ordering::Equal => {}
        }
        if self.train.s > 0.001 {
            Some(0)
        } else if self.train.s < -0.001 {
            Some(1)
        } else {
            None
        }
    }

    /// Main Crown Train tick: escort movement, Siege Ram, armed roof cannon,
    /// Summit Overlook Beacon, and 18:00 regulation + Last Stand Overtime clock.
    pub(super) fn step_crown_train(
        &mut self,
        inputs: &[(u8, Input)],
        dt: f32,
        events: &mut Vec<Value>,
    ) {
        if !self.is_crown_train() || self.kind != 1 || self.time < DRAFT || self.starts_in() > 0.0 {
            return;
        }
        for od in &mut self.train.overdrive {
            *od = (*od - dt).max(0.0);
        }
        for cd in &mut self.train.reclaim_cd {
            *cd = (*cd - dt).max(0.0);
        }
        self.train.gate_pause = (self.train.gate_pause - dt).max(0.0);
        self.step_train_movement(dt, events);
        self.step_train_siege_ram(dt, events);
        self.step_train_cannon(dt, events);
        self.step_summit_beacon(inputs, dt, events);
        self.step_train_clock(dt, events);
    }

    fn step_train_movement(&mut self, dt: f32, events: &mut Vec<Value>) {
        let tx = self.train.x;
        let tz = self.train.z;
        let mut blue: Vec<(usize, f32)> = Vec::new();
        let mut red: Vec<(usize, f32)> = Vec::new();
        for (i, p) in self.players.iter().enumerate() {
            if !p.in_play() {
                continue;
            }
            let d = (p.runner.x - tx).hypot(p.runner.z - tz);
            if d <= TRAIN_ESCORT_RADIUS {
                if p.team == 0 {
                    blue.push((i, d));
                } else {
                    red.push((i, d));
                }
            }
        }
        self.train.escort_counts = [blue.len() as u8, red.len() as u8];
        self.train.contested = !blue.is_empty() && !red.is_empty();
        self.train.downhill = false;
        self.train.push_speed = 0.0;

        // Warmth Healing Aura for champions fighting on or escorting the Train
        // (gentle in-combat sustain; 2x faster when out of combat >= 3.0s).
        for &(idx, _) in blue.iter().chain(red.iter()) {
            let p = &mut self.players[idx];
            let ooc_mult = if self.time - p.hurt_at >= 3.0 { 2.0 } else { 1.0 };
            let stats = p.stats();
            Self::heal_one(p, stats.health * TRAIN_WARMTH_HP_SHARE * ooc_mult * dt);
            p.mana = (p.mana + stats.mana * TRAIN_WARMTH_MANA_SHARE * ooc_mult * dt).min(stats.mana);
        }

        // Steady 1s passive + payload-escort XP & gold pulse (pure 5v5 brawl, no minion waves).
        self.train.xp_tick -= dt;
        if self.train.xp_tick <= 0.0 {
            self.train.xp_tick += 1.0;
            for idx in 0..self.players.len() {
                if self.players[idx].selected {
                    self.gain_xp(idx, TRAIN_PASSIVE_XP_PER_SEC, events);
                }
            }
            for &(idx, _) in blue.iter().chain(red.iter()) {
                self.players[idx].earn(TRAIN_ESCORT_GOLD_PER_SEC);
                self.gain_xp(idx, TRAIN_ESCORT_XP_PER_SEC, events);
            }
        }

        // Steam Overdrive escort shield pulse every 3.0s.
        self.train.overdrive_shield_cd = (self.train.overdrive_shield_cd - dt).max(0.0);
        if self.train.overdrive_shield_cd <= 0.0 {
            self.train.overdrive_shield_cd = 3.0;
            for (team, group) in [(0u8, &blue), (1u8, &red)] {
                if self.train.overdrive[team as usize] > 0.0 {
                    for &(idx, _) in group {
                        let sh = 65.0 + 7.0 * f32::from(self.players[idx].level);
                        self.add_shield(idx, sh, 3.0, None, TAG_ITEM);
                    }
                }
            }
        }

        if self.train.contested || self.train.gate_pause > 0.0 {
            return;
        }
        let (push_team, escorts) = if !blue.is_empty() {
            (0u8, &blue)
        } else if !red.is_empty() {
            (1u8, &red)
        } else {
            return;
        };

        // Nearest pushing champion claims Train Leader & allegiance.
        if let Some(&(nearest, _)) = escorts.iter().min_by(|a, b| a.1.total_cmp(&b.1)) {
            let seat = self.players[nearest].seat;
            let prev_owner = self.train.owner;
            let prev_leader = self.train.leader_seat;
            self.train.owner = Some(push_team);
            self.train.leader_seat = Some(seat);
            if prev_owner != Some(push_team) || prev_leader != Some(seat) {
                events.push(json!({
                    "kind": "crowntrain_owner",
                    "team": push_team,
                    "leader_seat": seat,
                    "wave_flip": false,
                    "x": self.train.x,
                    "z": self.train.z,
                }));
            }
        }

        // Track deep enemy pushes so defenders earn a Track Reclaim Bounty once when reversing it.
        if push_team == 1 && self.train.s <= -0.45 && self.train.reclaim_cd[0] <= 0.0 {
            self.train.reclaim_armed[0] = true;
        }
        if push_team == 0 && self.train.s >= 0.45 && self.train.reclaim_cd[1] <= 0.0 {
            self.train.reclaim_armed[1] = true;
        }

        let dir = if push_team == 0 { 1.0_f32 } else { -1.0_f32 };
        let downhill = (push_team == 0 && self.train.s < -0.02)
            || (push_team == 1 && self.train.s > 0.02);
        self.train.downhill = downhill;

        if downhill
            && self.train.reclaim_armed[push_team as usize]
            && self.train.reclaim_cd[push_team as usize] <= 0.0
        {
            self.train.reclaim_armed[push_team as usize] = false;
            self.train.reclaim_cd[push_team as usize] = 45.0;
            for &(idx, _) in escorts {
                self.players[idx].earn(TRAIN_RECLAIM_BOUNTY_GOLD);
                self.gain_xp(idx, TRAIN_RECLAIM_BOUNTY_XP, events);
            }
            events.push(json!({
                "kind": "crowntrain_reclaim_bounty",
                "team": push_team,
                "gold": TRAIN_RECLAIM_BOUNTY_GOLD,
                "x": self.train.x,
                "z": self.train.z,
            }));
        }

        let count_scale = TRAIN_SPEED_SCALE[(escorts.len().saturating_sub(1)).min(4)];
        let downhill_mult = if downhill { 1.0 + TRAIN_DOWNHILL_BONUS } else { 1.0 };
        let overdrive_mult = if self.train.overdrive[push_team as usize] > 0.0 {
            1.0 + TRAIN_OVERDRIVE_SPEED
        } else {
            1.0
        };
        let steam_mult = self.train_late_steam_scale();
        let world_speed =
            TRAIN_BASE_SPEED * count_scale * downhill_mult * overdrive_mult * steam_mult;
        self.train.push_speed = world_speed * dir;

        // Convert world speed along the S-curve into `ds`.
        let dz_ds = TRAIN_RAIL_AMP_Z * std::f32::consts::PI
            * (self.train.s * std::f32::consts::PI).cos();
        let arc_per_s = TRAIN_RAIL_HALF_X.hypot(dz_ds).max(1.0);
        let mut next_s = (self.train.s + dir * world_speed * dt / arc_per_s).clamp(-0.91, 0.91);

        // Clamp just ahead of the nearest standing enemy Checkpoint Gate so the Train parks
        // and deploys its Siege Ram instead of rolling past a living barrier.
        let enemy_team = 1 - push_team;
        let stop_margin = 0.065;
        for gate_tier in 0..(TRAIN_GATE_S.len() as u8) {
            let alive = self
                .towers
                .iter()
                .any(|t| t.team == enemy_team && t.tier == gate_tier && t.hp > 0.0);
            if alive {
                let gate_s = if enemy_team == 1 {
                    TRAIN_GATE_S[gate_tier as usize]
                } else {
                    -TRAIN_GATE_S[gate_tier as usize]
                };
                if push_team == 0 {
                    let cap = gate_s - stop_margin;
                    if self.train.s <= cap + 0.02 && next_s > cap {
                        next_s = cap;
                    }
                } else {
                    let cap = gate_s + stop_margin;
                    if self.train.s >= cap - 0.02 && next_s < cap {
                        next_s = cap;
                    }
                }
                break;
            }
        }

        self.train.s = next_s;
        let (nx, nz) = train_rail_point(next_s);
        let (tan_x, tan_z) = train_rail_tangent(next_s);
        self.train.x = nx;
        self.train.z = nz;
        self.train.yaw = (tan_x * dir).atan2(tan_z * dir);
    }

    fn step_train_siege_ram(&mut self, dt: f32, events: &mut Vec<Value>) {
        self.train.sieging_gate = None;
        self.train.sieging_crown = None;
        let Some(owner) = self.train.owner else { return };
        // Siege Ram only fires when the Train is actively escorted & uncontested!
        if self.train.contested || self.train.escort_counts[owner as usize] == 0 {
            return;
        }
        let enemy_team = 1 - owner;
        let steam = self.train_late_steam_scale();
        let od_mult = if self.train.overdrive[owner as usize] > 0.0 {
            1.0 + TRAIN_OVERDRIVE_RAM
        } else {
            1.0
        };
        let minutes = ((self.time - DRAFT) / 60.0).max(0.0);
        let gate_ram_dmg = (TRAIN_SIEGE_RAM_DMG + 22.0 * minutes) * od_mult * steam;
        let crown_ram_dmg = (TRAIN_CROWN_RAM_DMG + 28.0 * minutes) * od_mult * steam;

        let gate_target = self
            .towers
            .iter()
            .enumerate()
            .filter(|(idx, t)| {
                t.team == enemy_team
                    && t.hp > 0.0
                    && self.tower_open(*idx)
                    && (self.train.x - t.x).hypot(self.train.z - t.z) <= TRAIN_SIEGE_RAM_REACH
            })
            .min_by(|(_, a), (_, b)| {
                (self.train.x - a.x)
                    .hypot(self.train.z - a.z)
                    .total_cmp(&(self.train.x - b.x).hypot(self.train.z - b.z))
            })
            .map(|(idx, _)| idx);

        if let Some(gate_idx) = gate_target {
            self.train.sieging_gate = Some(gate_idx);
            self.train.ram_cd -= dt;
            if self.train.ram_cd <= 0.0 {
                self.train.ram_cd = TRAIN_SIEGE_RAM_INTERVAL;
                self.damage_tower(gate_idx, gate_ram_dmg, events);
                let t = &self.towers[gate_idx];
                events.push(json!({
                    "kind": "crowntrain_ram",
                    "team": owner,
                    "x": t.x,
                    "z": t.z,
                    "damage": gate_ram_dmg,
                    "crown": false,
                }));
            }
            return;
        }

        // Crown Station Siege Mode once both enemy Gates are down.
        let enemy_usize = enemy_team as usize;
        if self.crown_open(owner as usize) && self.train_sieging_crown(enemy_usize) {
            self.train.sieging_crown = Some(enemy_team);
            self.train.ram_cd -= dt;
            if self.train.ram_cd <= 0.0 {
                self.train.ram_cd = TRAIN_SIEGE_RAM_INTERVAL;
                self.damage_crown(enemy_usize, crown_ram_dmg, None, events);
                let crown = self.layout().crowns[enemy_usize];
                events.push(json!({
                    "kind": "crowntrain_ram",
                    "team": owner,
                    "x": crown.0,
                    "z": crown.1,
                    "damage": crown_ram_dmg,
                    "crown": true,
                }));
            }
        }
    }

    fn step_train_cannon(&mut self, dt: f32, events: &mut Vec<Value>) {
        self.train.cannon_target_seat = None;
        self.train.cannon_fire_flash = (self.train.cannon_fire_flash - dt).max(0.0);
        let Some(owner) = self.train.owner else {
            self.train.cannon_aim_yaw = self.train.yaw;
            return;
        };
        let leader_alive_near = self.train.leader_seat.is_some_and(|seat| {
            self.players.iter().any(|p| {
                p.seat == seat
                    && p.team == owner
                    && p.in_play()
                    && (p.runner.x - self.train.x).hypot(p.runner.z - self.train.z)
                        <= TRAIN_LEADER_AURA_RANGE
            })
        });
        let rate = if leader_alive_near {
            1.0 + TRAIN_LEADER_FIRE_RATE_BONUS
        } else {
            1.0
        };
        self.train.cannon_cd = (self.train.cannon_cd - dt * rate).max(0.0);

        let (tx, tz) = (self.train.x, self.train.z);
        let minutes = ((self.time - DRAFT) / 60.0).max(0.0);
        let enemy_team = 1 - owner;

        let threat_champ = self
            .players
            .iter()
            .enumerate()
            .filter(|(idx, p)| {
                p.team == enemy_team
                    && p.in_play()
                    && !p.effects.untouchable()
                    && !self.hidden_from_team(owner, *idx)
                    && (p.runner.x - tx).hypot(p.runner.z - tz) <= TRAIN_CANNON_RANGE
            })
            .min_by(|(_, a), (_, b)| {
                let a_aggro = a.struck.iter().any(|(_, at)| self.time - *at <= 3.0);
                let b_aggro = b.struck.iter().any(|(_, at)| self.time - *at <= 3.0);
                b_aggro.cmp(&a_aggro).then_with(|| {
                    (a.runner.x - tx)
                        .hypot(a.runner.z - tz)
                        .total_cmp(&(b.runner.x - tx).hypot(b.runner.z - tz))
                })
            })
            .map(|(idx, p)| (idx, p.seat, p.runner.x, p.runner.z));

        let champion_attacking_ally = threat_champ.filter(|(idx, _, _, _)| {
            self.players[*idx]
                .struck
                .iter()
                .any(|(_, at)| self.time - *at <= 3.0)
        });

        if let Some((_, _, cx, cz)) = champion_attacking_ally.or(threat_champ) {
            self.train.cannon_aim_yaw = (cx - tx).atan2(cz - tz);
        } else if let Some(gate_idx) = self.train.sieging_gate {
            let (gx, gz) = (self.towers[gate_idx].x, self.towers[gate_idx].z);
            self.train.cannon_aim_yaw = (gx - tx).atan2(gz - tz);
        } else {
            self.train.cannon_aim_yaw = self.train.yaw;
        }

        if self.train.cannon_cd > 0.0 {
            return;
        }

        if let Some((idx, seat, cx, cz)) = champion_attacking_ally.or(threat_champ) {
            self.train.cannon_cd = TRAIN_CANNON_RELOAD;
            self.train.cannon_target_seat = Some(seat);
            self.train.cannon_aim_yaw = (cx - tx).atan2(cz - tz);
            self.train.cannon_fire_flash = 0.24;
            let dmg = TRAIN_CANNON_CHAMP_DMG + 6.5 * minutes;
            self.deal_damage(
                idx,
                Hit::new(dmg, DamageType::Physical, Origin::Pet, CAST_BASIC),
                events,
            );
            events.push(json!({
                "kind": "crowntrain_cannon_shot",
                "team": owner,
                "x": tx,
                "z": tz,
                "target_x": cx,
                "target_z": cz,
                "target_seat": seat,
                "damage": dmg,
            }));
            return;
        }
        if !self.train.contested && self.train.escort_counts[owner as usize] > 0 {
            if let Some(gate_idx) = self.train.sieging_gate {
                self.train.cannon_cd = TRAIN_CANNON_RELOAD;
                let dmg = TRAIN_CANNON_GATE_DMG + 10.0 * minutes;
                let (gx, gz) = (self.towers[gate_idx].x, self.towers[gate_idx].z);
                self.train.cannon_aim_yaw = (gx - tx).atan2(gz - tz);
                self.train.cannon_fire_flash = 0.24;
                self.damage_tower(gate_idx, dmg, events);
                events.push(json!({
                    "kind": "crowntrain_cannon_shot",
                    "team": owner,
                    "x": tx,
                    "z": tz,
                    "target_x": gx,
                    "target_z": gz,
                    "damage": dmg,
                }));
            }
        }
    }

    /// Single contested high-ground objective ("Summit Overlook Beacon"):
    /// Unlocks at 90s post-draft, 3.0s uncontested capture (damage interrupts),
    /// grants 35s Steam Overdrive + team gold/XP, then respawns after 90s.
    fn step_summit_beacon(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        let (bx, bz, phase) = (
            self.train.beacon.x,
            self.train.beacon.z,
            self.train.beacon.phase,
        );
        match phase {
            BeaconPhase::Locked | BeaconPhase::Respawning => {
                self.train.beacon.timer = (self.train.beacon.timer - dt).max(0.0);
                if self.train.beacon.timer <= 0.0 {
                    self.train.beacon.phase = BeaconPhase::Ready;
                    self.train.beacon.owner = None;
                    self.train.beacon.capture_progress = 0.0;
                    self.train.beacon.capturing_team = None;
                    self.train.beacon.capturing_seat = None;
                    events.push(json!({
                        "kind": "crowntrain_beacon_ready",
                        "x": bx,
                        "z": bz,
                    }));
                }
            }
            BeaconPhase::Ready => {
                let mut near = [Vec::new(), Vec::new()];
                for p in &self.players {
                    if !p.in_play() {
                        continue;
                    }
                    if (p.runner.x - bx).hypot(p.runner.z - bz) <= TRAIN_BEACON_RADIUS {
                        near[p.team as usize].push(p.seat);
                    }
                }
                if !near[0].is_empty() && !near[1].is_empty() {
                    self.train.beacon.capture_progress = 0.0;
                    self.train.beacon.capturing_team = None;
                    self.train.beacon.capturing_seat = None;
                } else if let Some((team, seats)) = if !near[0].is_empty() {
                    Some((0u8, &near[0]))
                } else if !near[1].is_empty() {
                    Some((1u8, &near[1]))
                } else {
                    None
                } {
                    let interacting = seats.iter().any(|&s| self.interacting(s, inputs));
                    let speed = if seats.len() >= 2 { 1.35 } else { 1.0 }
                        * if interacting { 1.25 } else { 1.0 };
                    let b = &mut self.train.beacon;
                    if b.capturing_team != Some(team) {
                        b.capturing_team = Some(team);
                        b.capturing_seat = Some(seats[0]);
                        b.capture_progress = 0.0;
                    }
                    b.capture_progress = (b.capture_progress + dt * speed).min(TRAIN_BEACON_CAPTURE);
                    if b.capture_progress >= TRAIN_BEACON_CAPTURE {
                        let seat = seats[0];
                        b.phase = BeaconPhase::Active;
                        b.owner = Some(team);
                        b.timer = TRAIN_OVERDRIVE_SECONDS;
                        b.capture_progress = TRAIN_BEACON_CAPTURE;
                        self.train.overdrive[team as usize] = TRAIN_OVERDRIVE_SECONDS;
                        for idx in 0..self.players.len() {
                            if self.players[idx].team == team && self.players[idx].selected {
                                self.players[idx].earn(TRAIN_BEACON_GOLD);
                                self.gain_xp(idx, TRAIN_BEACON_XP, events);
                            }
                        }
                        events.push(json!({
                            "kind": "crowntrain_overdrive",
                            "team": team,
                            "seat": seat,
                            "seconds": TRAIN_OVERDRIVE_SECONDS,
                            "x": bx,
                            "z": bz,
                        }));
                    }
                } else {
                    let b = &mut self.train.beacon;
                    b.capture_progress = (b.capture_progress - dt * 0.8).max(0.0);
                    if b.capture_progress <= 0.0 {
                        b.capturing_team = None;
                        b.capturing_seat = None;
                    }
                }
            }
            BeaconPhase::Active => {
                self.train.beacon.timer = (self.train.beacon.timer - dt).max(0.0);
                if self.train.beacon.timer <= 0.0 {
                    self.train.beacon.phase = BeaconPhase::Respawning;
                    self.train.beacon.owner = None;
                    self.train.beacon.timer = TRAIN_BEACON_RESPAWN;
                    self.train.beacon.capture_progress = 0.0;
                    self.train.beacon.capturing_team = None;
                    self.train.beacon.capturing_seat = None;
                }
            }
        }
    }

    /// 18:00 regulation clock + 5.0s Overtime ("Last Stand") fuse while the trailing team
    /// (or either team when tied) pushes or contests the Crown Train.
    fn step_train_clock(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.ending.is_some() || self.result.is_some() {
            return;
        }
        if self.time < self.limit() {
            return;
        }
        let leading = self.train_leading_team();
        let kept_alive = match leading {
            Some(lead) => {
                let trailing = (1 - lead) as usize;
                self.train.escort_counts[trailing] > 0
            }
            None => self.train.escort_counts[0] + self.train.escort_counts[1] > 0,
        };
        if !self.train.overtime {
            if kept_alive {
                self.train.overtime = true;
                self.train.overtime_left = TRAIN_OVERTIME_FUSE;
                events.push(json!({
                    "kind": "crowntrain_overtime",
                    "fuse": TRAIN_OVERTIME_FUSE,
                    "x": self.train.x,
                    "z": self.train.z,
                }));
            } else {
                self.finish();
            }
            return;
        }
        if kept_alive {
            self.train.overtime_left = TRAIN_OVERTIME_FUSE;
        } else {
            self.train.overtime_left = (self.train.overtime_left - dt).max(0.0);
            if self.train.overtime_left <= 0.0 {
                self.finish();
            }
        }
    }

    pub(super) fn train_view(&self) -> Value {
        let b = &self.train.beacon;
        json!({
            "s": (self.train.s * 1000.0).round() / 1000.0,
            "x": (self.train.x * 100.0).round() / 100.0,
            "z": (self.train.z * 100.0).round() / 100.0,
            "yaw": (self.train.yaw * 100.0).round() / 100.0,
            "owner": self.train.owner,
            "leader_seat": self.train.leader_seat,
            "contested": self.train.contested,
            "escort_counts": self.train.escort_counts,
            "push_speed": (self.train.push_speed * 100.0).round() / 100.0,
            "downhill": self.train.downhill,
            "sieging_gate": self.train.sieging_gate,
            "sieging_crown": self.train.sieging_crown,
            "cannon_target_seat": self.train.cannon_target_seat,
            "cannon_aim_yaw": (self.train.cannon_aim_yaw * 100.0).round() / 100.0,
            "cannon_fire_flash": (self.train.cannon_fire_flash * 100.0).round() / 100.0,
            "overtime": self.train.overtime,
            "overtime_left": (self.train.overtime_left * 10.0).round() / 10.0,
            "overdrive": [
                (self.train.overdrive[0] * 10.0).round() / 10.0,
                (self.train.overdrive[1] * 10.0).round() / 10.0,
            ],
            "beacon": {
                "x": b.x,
                "z": b.z,
                "radius": TRAIN_BEACON_RADIUS,
                "phase": b.phase.code(),
                "owner": b.owner,
                "capturing_team": b.capturing_team,
                "progress": (b.capture_progress / TRAIN_BEACON_CAPTURE).clamp(0.0, 1.0),
                "timer": (b.timer * 10.0).round() / 10.0,
            },
            "teleporters": [],
            "overlook_cannons": [],
            "couriers": [],
            "field_pickups": [],
            "train_shells": [],
            "frost_mines": [],
        })
    }

    /// 5v5 Crown Train bot decision:
    /// - Sprint back to the Train using free Payload Boots (+65% OOC speed toward the payload).
    /// - 3 Core Escorts (`slot 0, 1, 2`) stay glued to the Train, pushing Gates/Station and fighting on the rail.
    /// - 2 Flex Flankers (`slot 3, 4`) rotate to capture/contest the Summit Overlook Beacon when Ready
    ///   (unless their own base is under urgent siege), otherwise fight right beside the Train!
    pub(super) fn bot_crown_train(&mut self, index: usize) -> Option<Input> {
        if !self.is_crown_train() || self.time < DRAFT {
            return None;
        }
        let p = &self.players[index];
        if !p.in_play() {
            return None;
        }
        let hp_ratio = p.hp / p.stats().health.max(1.0);
        let px = p.runner.x;
        let pz = p.runner.z;
        let team = p.team;
        let layout = self.layout();

        // Low HP retreat to warming hut (unless we can finish a critically low foe right here).
        let can_finish_now = hp_ratio >= 0.18
            && self.players.iter().enumerate().any(|(ei, e)| {
                e.team != team
                    && e.in_play()
                    && !e.effects.untouchable()
                    && !self.hidden_from(index, ei)
                    && (e.runner.x - px).hypot(e.runner.z - pz) <= p.stats().range.max(5.5)
                    && e.hp / e.stats().health.max(1.0) < 0.20
            });
        if hp_ratio < 0.28 && !can_finish_now {
            let hut = layout.huts[team as usize];
            let wp = layout.bot_path(p, hut);
            let (dx, dz) = (wp.0 - px, wp.1 - pz);
            let d = dx.hypot(dz).max(0.01);
            return Some(Input {
                stick: Stick { x: dx / d, z: dz / d },
                yaw: dx.atan2(dz),
                ..Default::default()
            });
        }

        // Opportunistic kill: never stroll past a killable enemy champion.
        if let Some(input) = self.bot_opportunistic_kill(index) {
            return Some(input);
        }

        // Answer human teammate pings (`fall_back`, `help`, `on_my_way`, `look`) on the Payload map too.
        if let Some(input) = self.bot_answer_human_ping(index) {
            return Some(input);
        }

        let p = &self.players[index];
        let is_flanker = p.slot >= 3;
        let urgent_base = (team == 0 && self.train.s <= -0.58)
            || (team == 1 && self.train.s >= 0.58);
        let train_pos = (self.train.x, self.train.z);
        let enemy_team = 1 - team;

        let foe_score = |e: &Fighter| -> f32 {
            let gap = (e.runner.x - px).hypot(e.runner.z - pz);
            let hp_share = (e.hp + e.effects.shield()) / e.stats().health.max(1.0);
            let class_w = match CHAMPION_STATS[e.champ % CHAMPIONS.len()].class {
                Class::Carry | Class::Assassin => 0.78,
                Class::Caster | Class::Support => 0.84,
                Class::Control => 0.90,
                Class::Skirmisher => 0.96,
                Class::Frontline => 1.15,
            };
            let leader_w = if self.train.leader_seat == Some(e.seat) { 0.72 } else { 1.0 };
            let cc_w = if e.effects.cannot_move() { 0.82 } else { 1.0 };
            (gap * 0.45 + hp_share * 6.0) * class_w * leader_w * cc_w
        };

        // Contest / pre-rotate to the Summit Overlook Beacon when Ready or opening within 6s.
        let beacon_open_soon = self.train.beacon.phase == BeaconPhase::Ready
            || (matches!(
                self.train.beacon.phase,
                BeaconPhase::Locked | BeaconPhase::Respawning
            ) && self.train.beacon.timer <= 6.0);
        if is_flanker && !urgent_base && !self.train.overtime && beacon_open_soon {
            let (bx, bz) = (self.train.beacon.x, self.train.beacon.z);
            let dist = (bx - px).hypot(bz - pz);
            if dist <= 58.0 {
                // Fight any enemy contesting the Beacon first (prioritizing CC'd/squishy/leader foes).
                let beacon_foe = self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(ei, e)| {
                        e.team != team
                            && e.in_play()
                            && !e.effects.untouchable()
                            && !self.hidden_from(index, *ei)
                            && (e.runner.x - bx).hypot(e.runner.z - bz) <= 10.0
                            && (e.runner.x - px).hypot(e.runner.z - pz) <= 11.5
                    })
                    .min_by(|(_, a), (_, b)| foe_score(a).total_cmp(&foe_score(b)));
                if let Some((ei, enemy)) = beacon_foe {
                    let (dx, dz) = (enemy.runner.x - px, enemy.runner.z - pz);
                    let gap = dx.hypot(dz).max(0.01);
                    let range = p.stats().range;
                    let hold = if is_melee(p.champ) { range * 0.8 } else { range * 0.85 };
                    let shorter_foe = is_melee(enemy.champ) || enemy.stats().range + 1.5 < range;
                    let orb = bot_tier(p.skill) != BotTier::Easy
                        && p.auto_cd > 0.18
                        && p.auto_windup <= 0.0
                        && p.kit.roost <= 0.0;
                    let stick = if gap > hold {
                        Stick { x: dx / gap, z: dz / gap }
                    } else if !is_melee(p.champ)
                        && shorter_foe
                        && (gap < range * 0.56 || (orb && gap < range * 0.80))
                    {
                        let (mut bx_k, mut bz_k) = (-dx / gap, -dz / gap);
                        if layout.in_wall(px + bx_k * 1.4, pz + bz_k * 1.4, 0.5) {
                            let side = if team == 0 { 1.0 } else { -1.0 };
                            let (t1x, t1z) = (-dz / gap * side, dx / gap * side);
                            if !layout.in_wall(px + t1x * 1.4, pz + t1z * 1.4, 0.5) {
                                bx_k = t1x;
                                bz_k = t1z;
                            } else if !layout.in_wall(px - t1x * 1.4, pz - t1z * 1.4, 0.5) {
                                bx_k = -t1x;
                                bz_k = -t1z;
                            }
                        }
                        Stick { x: bx_k, z: bz_k }
                    } else {
                        Stick::default()
                    };
                    return Some(Input {
                        stick,
                        yaw: dx.atan2(dz),
                        arena_target: Some(ArenaTarget::Champion { seat: enemy.seat }),
                        fire: gap < aimed_range(p.champ, 0) - 0.3
                            && p.cooldown[0] <= 0.0
                            && !self.bot_runewisp_waits_for_mark(index, ei),
                        jump: gap < 6.5 && p.cooldown[1] <= 0.0,
                        crouch: !matches!(p.champ, 4 | 8) && gap > 3.5 && gap < 8.5 && p.cooldown[2] <= 0.0,
                        press: (gap < 6.0 && p.cooldown[3] <= 0.0).then_some(crate::bout::Press::Both),
                        ..Default::default()
                    });
                }
                let wp = layout.bot_path(p, (bx, bz));
                let (dx, dz) = (wp.0 - px, wp.1 - pz);
                let d = dx.hypot(dz).max(0.01);
                return Some(Input {
                    stick: if dist > 1.8 {
                        Stick { x: dx / d, z: dz / d }
                    } else {
                        Stick::default()
                    },
                    yaw: dx.atan2(dz),
                    pitch: if self.train.beacon.phase == BeaconPhase::Ready && dist <= TRAIN_BEACON_RADIUS {
                        1.4
                    } else {
                        0.0
                    },
                    ..Default::default()
                });
            }
        }

        // Stop trickling 1-by-1 into an outnumbered Train fight when allies are right behind us
        // (never stall during Overtime Last Stand!).
        if !self.train.overtime {
            if let Some(regroup) = self.bot_regroup_input(index, train_pos) {
                return Some(regroup);
            }
        }

        // Escort / Contest the Crown Train, siege open Gates/Station, and fight enemies on the rail!
        let to_train = (train_pos.0 - px).hypot(train_pos.1 - pz);

        let enemy_crown = layout.crowns[enemy_team as usize];
        let to_crown = (enemy_crown.0 - px).hypot(enemy_crown.1 - pz);
        if self.crown_open(team as usize) && to_crown <= 13.0 {
            let range = p.stats().range;
            let (dx, dz) = (enemy_crown.0 - px, enemy_crown.1 - pz);
            let d = to_crown.max(0.01);
            return Some(Input {
                stick: if to_crown > range * 0.85 {
                    Stick { x: dx / d, z: dz / d }
                } else {
                    Stick::default()
                },
                yaw: dx.atan2(dz),
                arena_target: Some(ArenaTarget::Crown),
                ..Default::default()
            });
        }

        if let Some(gate_idx) = self.train.sieging_gate {
            let gate = &self.towers[gate_idx];
            if gate.team == enemy_team && gate.hp > 0.0 {
                let to_gate = (gate.x - px).hypot(gate.z - pz);
                let nearby_enemy = self.players.iter().enumerate().find(|(ei, e)| {
                    e.team == enemy_team
                        && e.in_play()
                        && !self.hidden_from(index, *ei)
                        && (e.runner.x - px).hypot(e.runner.z - pz) <= 6.5
                });
                if nearby_enemy.is_none() && to_gate <= 14.0 {
                    let range = p.stats().range;
                    let (dx, dz) = (gate.x - px, gate.z - pz);
                    let d = to_gate.max(0.01);
                    return Some(Input {
                        stick: if to_gate > range * 0.85 {
                            Stick { x: dx / d, z: dz / d }
                        } else {
                            Stick::default()
                        },
                        yaw: dx.atan2(dz),
                        arena_target: Some(ArenaTarget::Tower { index: gate_idx as u8 }),
                        ..Default::default()
                    });
                }
            }
        }

        // Fight highest-priority visible enemy champion near the Train (Train Leader / CC'd / squishy carries first).
        let foe = self
            .players
            .iter()
            .enumerate()
            .filter(|(ei, e)| {
                e.team == enemy_team
                    && e.in_play()
                    && !e.effects.untouchable()
                    && !self.hidden_from(index, *ei)
                    && (e.runner.x - px).hypot(e.runner.z - pz) <= 11.5
            })
            .min_by(|(_, a), (_, b)| foe_score(a).total_cmp(&foe_score(b)));

        if let Some((ei, enemy)) = foe {
            let (dx, dz) = (enemy.runner.x - px, enemy.runner.z - pz);
            let gap = dx.hypot(dz).max(0.01);
            let range = p.stats().range;
            let hold = if is_melee(p.champ) { range * 0.8 } else { range * 0.85 };
            let shorter_foe = is_melee(enemy.champ) || enemy.stats().range + 1.5 < range;
            let orb = bot_tier(p.skill) != BotTier::Easy
                && p.auto_cd > 0.18
                && p.auto_windup <= 0.0
                && p.kit.roost <= 0.0;
            let stick = if gap > hold {
                Stick { x: dx / gap, z: dz / gap }
            } else if !is_melee(p.champ)
                && shorter_foe
                && (gap < range * 0.56 || (orb && gap < range * 0.80))
            {
                let (mut bx_k, mut bz_k) = (-dx / gap, -dz / gap);
                if layout.in_wall(px + bx_k * 1.4, pz + bz_k * 1.4, 0.5) {
                    let side = if team == 0 { 1.0 } else { -1.0 };
                    let (t1x, t1z) = (-dz / gap * side, dx / gap * side);
                    if !layout.in_wall(px + t1x * 1.4, pz + t1z * 1.4, 0.5) {
                        bx_k = t1x;
                        bz_k = t1z;
                    } else if !layout.in_wall(px - t1x * 1.4, pz - t1z * 1.4, 0.5) {
                        bx_k = -t1x;
                        bz_k = -t1z;
                    }
                }
                Stick { x: bx_k, z: bz_k }
            } else {
                let (tdx, tdz) = (train_pos.0 - px, train_pos.1 - pz);
                let td = tdx.hypot(tdz).max(0.01);
                if td > TRAIN_ESCORT_RADIUS * 0.65 {
                    Stick { x: tdx / td, z: tdz / td }
                } else {
                    Stick::default()
                }
            };
            return Some(Input {
                stick,
                yaw: dx.atan2(dz),
                arena_target: Some(ArenaTarget::Champion { seat: enemy.seat }),
                fire: gap < aimed_range(p.champ, 0) - 0.3
                    && p.cooldown[0] <= 0.0
                    && !self.bot_runewisp_waits_for_mark(index, ei),
                jump: gap < 6.5 && p.cooldown[1] <= 0.0,
                crouch: !matches!(p.champ, 4 | 8) && gap > 3.5 && gap < 8.5 && p.cooldown[2] <= 0.0,
                press: (gap < 6.0 && p.cooldown[3] <= 0.0).then_some(crate::bout::Press::Both),
                ..Default::default()
            });
        }

        // Class-aware escort formation: Frontline & Skirmishers zone ahead of the Train;
        // ranged Carries, Casters, Controls, and Supports hold behind the Train soaking Warmth,
        // spread across the rail width so teammates don't clump into AoE abilities.
        let dir = if team == 0 { 1.0_f32 } else { -1.0_f32 };
        let spread_z = (p.slot as f32 - 2.0) * 1.15;
        let forward_shift = match CHAMPION_STATS[p.champ % CHAMPIONS.len()].class {
            Class::Frontline => 3.2,
            Class::Skirmisher => 2.2,
            Class::Assassin => 1.2,
            Class::Control => -2.4,
            Class::Carry | Class::Caster | Class::Support => -3.5,
        };
        let escort_spot = (
            train_pos.0 + dir * forward_shift,
            train_pos.1 + spread_z,
        );
        let wp = layout.bot_path(p, escort_spot);
        let (wdx, wdz) = (wp.0 - px, wp.1 - pz);
        let wd = wdx.hypot(wdz).max(0.01);
        let stick = if to_train > 3.5 || (escort_spot.0 - px).hypot(escort_spot.1 - pz) > 2.2 {
            Stick { x: wdx / wd, z: wdz / wd }
        } else {
            Stick::default()
        };

        Some(Input {
            stick,
            yaw: wdx.atan2(wdz),
            ..Default::default()
        })
    }
}
