//! Retro Trophies — declarative RAM-watch achievement evaluator (RetroAchievements-style).
//!
//! Evaluates `read_system_ram()` bytes from `LibretroCore` (or `HyperPuckCore`) every frame
//! with zero overhead and fires one-shot `TrophyUnlock` events that report straight to
//! `/party/emu/trophies` -> Tawks `milestone_event`!

use crate::builtin_core::BUILTIN_CORE_ID;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RamValueSize {
    U8,
    U16Le,
    U32Le,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RamOp {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    /// Triggers when value strictly increases from the previous frame and is >= `value`.
    IncreasedToAtLeast,
    BitSet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RamCondition {
    pub offset: usize,
    pub size: RamValueSize,
    pub op: RamOp,
    pub value: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrophyRule {
    pub id: String,
    pub title: String,
    pub description: String,
    /// Match substring against `rom_title`, `rom_sha256`, or `core_id` (case-insensitive).
    pub target_match: String,
    pub conditions: Vec<RamCondition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrophyUnlock {
    pub trophy_id: String,
    pub title: String,
    pub description: String,
    pub frame: u64,
}

fn read_val(ram: &[u8], offset: usize, size: RamValueSize) -> Option<u32> {
    match size {
        RamValueSize::U8 => ram.get(offset).map(|&b| b as u32),
        RamValueSize::U16Le => {
            if offset + 2 <= ram.len() {
                Some(u16::from_le_bytes([ram[offset], ram[offset + 1]]) as u32)
            } else {
                None
            }
        }
        RamValueSize::U32Le => {
            if offset + 4 <= ram.len() {
                Some(u32::from_le_bytes([
                    ram[offset],
                    ram[offset + 1],
                    ram[offset + 2],
                    ram[offset + 3],
                ]))
            } else {
                None
            }
        }
    }
}

/// Built-in Retro Trophy rules (Hyper Puck '94 + sample classic ROM rules extensible via `/nas/roms/trophies.json`).
pub fn builtin_trophy_rules() -> Vec<TrophyRule> {
    vec![
        TrophyRule {
            id: "hyperpuck_first_goal".into(),
            title: "First Blood '94".into(),
            description: "Score your first goal in Hyper Puck '94".into(),
            target_match: BUILTIN_CORE_ID.into(),
            conditions: vec![RamCondition {
                offset: 8,
                size: RamValueSize::U16Le,
                op: RamOp::IncreasedToAtLeast,
                value: 1,
            }],
        },
        TrophyRule {
            id: "hyperpuck_hat_trick".into(),
            title: "Arcade Hat Trick".into(),
            description: "Score 3 goals in a single match of Hyper Puck '94".into(),
            target_match: BUILTIN_CORE_ID.into(),
            conditions: vec![RamCondition {
                offset: 8,
                size: RamValueSize::U16Le,
                op: RamOp::Gte,
                value: 3,
            }],
        },
        TrophyRule {
            id: "hyperpuck_shutout_3".into(),
            title: "Brick Wall".into(),
            description: "Reach 3-0 without conceding a goal in Hyper Puck '94".into(),
            target_match: BUILTIN_CORE_ID.into(),
            conditions: vec![
                RamCondition {
                    offset: 8,
                    size: RamValueSize::U16Le,
                    op: RamOp::Gte,
                    value: 3,
                },
                RamCondition {
                    offset: 10,
                    size: RamValueSize::U16Le,
                    op: RamOp::Eq,
                    value: 0,
                },
            ],
        },
        TrophyRule {
            id: "hyperpuck_power_dash".into(),
            title: "Turbo Strike".into(),
            description: "Activate your paddle dash boost in Hyper Puck '94".into(),
            target_match: BUILTIN_CORE_ID.into(),
            conditions: vec![RamCondition {
                offset: 12,
                size: RamValueSize::U8,
                op: RamOp::Gt,
                value: 0,
            }],
        },
        // Example SNES RAM watch rule (Super Mario World: 0x0DBF = Coins in WRAM)
        TrophyRule {
            id: "smw_50_coins".into(),
            title: "Dinosaur Land Hoarder".into(),
            description: "Hold 50+ coins in Super Mario World".into(),
            target_match: "super mario world".into(),
            conditions: vec![RamCondition {
                offset: 0x0DBF,
                size: RamValueSize::U8,
                op: RamOp::Gte,
                value: 50,
            }],
        },
    ]
}

pub struct TrophyWatcher {
    rules: Vec<TrophyRule>,
    unlocked: HashSet<String>,
    prev_ram: Vec<u8>,
    recent_unlocks: Vec<TrophyUnlock>,
}

impl Default for TrophyWatcher {
    fn default() -> Self {
        Self::new(builtin_trophy_rules())
    }
}

impl TrophyWatcher {
    pub fn new(rules: Vec<TrophyRule>) -> Self {
        Self {
            rules,
            unlocked: HashSet::new(),
            prev_ram: Vec::new(),
            recent_unlocks: Vec::new(),
        }
    }

    pub fn extend_rules(&mut self, extra: Vec<TrophyRule>) {
        for r in extra {
            if !self.rules.iter().any(|existing| existing.id == r.id) {
                self.rules.push(r);
            }
        }
    }

    pub fn reset_ram_history(&mut self) {
        self.prev_ram.clear();
    }

    pub fn recent_unlocks(&self) -> &[TrophyUnlock] {
        &self.recent_unlocks
    }

    pub fn unlocked_count(&self) -> usize {
        self.unlocked.len()
    }

    /// Evaluates matching RAM rules for the current frame and returns any newly unlocked trophies.
    pub fn poll(
        &mut self,
        core_id: &str,
        rom_title: &str,
        rom_sha256: &str,
        frame: u64,
        ram: &[u8],
    ) -> Vec<TrophyUnlock> {
        if ram.is_empty() {
            return Vec::new();
        }
        let hay = format!("{core_id} {rom_title} {rom_sha256}").to_ascii_lowercase();
        let mut newly = Vec::new();

        for rule in &self.rules {
            if self.unlocked.contains(&rule.id) || rule.conditions.is_empty() {
                continue;
            }
            if !hay.contains(&rule.target_match.to_ascii_lowercase()) {
                continue;
            }
            let all_met = rule.conditions.iter().all(|cond| {
                let Some(cur) = read_val(ram, cond.offset, cond.size) else {
                    return false;
                };
                match cond.op {
                    RamOp::Eq => cur == cond.value,
                    RamOp::Ne => cur != cond.value,
                    RamOp::Gt => cur > cond.value,
                    RamOp::Gte => cur >= cond.value,
                    RamOp::Lt => cur < cond.value,
                    RamOp::BitSet => (cur & cond.value) == cond.value,
                    RamOp::IncreasedToAtLeast => {
                        let prev = read_val(&self.prev_ram, cond.offset, cond.size).unwrap_or(cur);
                        cur > prev && cur >= cond.value
                    }
                }
            });
            if all_met {
                self.unlocked.insert(rule.id.clone());
                let unlock = TrophyUnlock {
                    trophy_id: rule.id.clone(),
                    title: rule.title.clone(),
                    description: rule.description.clone(),
                    frame,
                };
                self.recent_unlocks.push(unlock.clone());
                newly.push(unlock);
            }
        }

        if self.prev_ram.len() != ram.len() {
            self.prev_ram.resize(ram.len(), 0);
        }
        self.prev_ram.copy_from_slice(ram);
        newly
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin_core::HyperPuckCore;
    use crate::{EmuCore, PadState};

    #[test]
    fn ram_watcher_triggers_trophy_once_when_dash_and_goal_occur() {
        let mut core = HyperPuckCore::new();
        let mut watcher = TrophyWatcher::default();

        // Prime initial RAM history
        let mut pads = [PadState::default(); 4];
        core.step(&pads, false);
        let first = watcher.poll(
            core.core_id(),
            core.rom_title(),
            core.rom_sha256(),
            1,
            core.read_system_ram(),
        );
        assert!(first.is_empty());

        // Press A to trigger dash boost -> unlocks `hyperpuck_power_dash` once
        pads[0].set(PadState::A, true);
        core.step(&pads, false);
        let unlocked = watcher.poll(
            core.core_id(),
            core.rom_title(),
            core.rom_sha256(),
            2,
            core.read_system_ram(),
        );
        assert_eq!(unlocked.len(), 1);
        assert_eq!(unlocked[0].trophy_id, "hyperpuck_power_dash");

        // Subsequent frame does NOT double-fire
        core.step(&pads, false);
        let dup = watcher.poll(
            core.core_id(),
            core.rom_title(),
            core.rom_sha256(),
            3,
            core.read_system_ram(),
        );
        assert!(dup.is_empty());
    }
}
