//! Chooseable F & G Rift Spells: Blink, Scorch, Mend, Shield, Mute, Freeze, Winter Storm, and Ice Line.
use super::*;

pub const RIFT_SPELLS: usize = 8;
pub const DEFAULT_SPELLS: [u8; 2] = [0, 1];
pub const SPELL_NAMES: [&str; 8] = [
    "Blink",
    "Scorch",
    "Mend",
    "Shield",
    "Mute",
    "Freeze",
    "Winter Storm",
    "Ice Line",
];
pub const SPELL_DESC: [&str; 8] = [
    "Instant wall-crossing blink toward your cursor.",
    "Burns a targeted enemy for true damage over 4 s, wounding and revealing them.",
    "Heals you and the nearest ally within 6.5 units and grants 25% Haste for 1.5 s.",
    "Grants an instant self-shield for 2.5 s.",
    "Silences, slows, blunts, and cuts an enemy champion's outgoing damage by 30%.",
    "Enters Stasis for 1.75 s, then shatters outward to slow nearby enemies.",
    "Summons a blizzard zone that pulses every 0.5 s to slow, blunt, and weaken enemies.",
    "Fires an ice hook that hits the first enemy champion, dealing magic damage and reeling them in.",
];
pub const SPELL_COOLDOWN: [f32; 8] = [180.0, 120.0, 150.0, 120.0, 135.0, 150.0, 135.0, 135.0];
pub const SPELL_RANGE: [f32; 8] = [5.2, 6.5, 6.5, 0.0, 6.5, 3.6, 7.0, 8.0];
pub const DRAFT_SPELL_CD_CAP: f32 = 6.0;

pub(super) fn normalize_spells(spells: [u8; 2]) -> [u8; 2] {
    let first = spells[0].min((RIFT_SPELLS - 1) as u8);
    let mut second = spells[1].min((RIFT_SPELLS - 1) as u8);
    if second == first {
        second = if first == 0 { 1 } else { 0 };
    }
    [first, second]
}

pub(super) fn bot_spells_for(
    position: Option<usize>,
    role: usize,
    champ: usize,
    seed: u64,
    seat: u8,
) -> [u8; 2] {
    let pick = ((seed ^ u64::from(seat) ^ (champ as u64).wrapping_mul(17)) & 1) as usize;
    match position {
        Some(0) => [[0, 3], [0, 6]][pick],
        Some(1) => [[0, 2], [0, 5]][pick],
        Some(2) => [[0, 4], [0, 6]][pick],
        Some(3) => [[0, 1], [0, 7]][pick],
        Some(4) => [[0, 1], [0, 5]][pick],
        _ => match role {
            0 => [[0, 3], [0, 6]][pick],
            1 => {
                if matches!(champ, 1 | SLEETJAW | NIGHTLYNX) {
                    [[0, 1], [0, 7]][pick]
                } else {
                    [[0, 2], [0, 5]][pick]
                }
            }
            3 => [[0, 4], [0, 6]][pick],
            _ => [[0, 1], [0, 7]][pick],
        },
    }
}

impl PetArena {
    pub(super) fn draft_spells(&mut self, index: usize, spells: [u8; 2]) {
        if self.kind != 1 || self.time >= DRAFT {
            return;
        }
        self.players[index].spells = normalize_spells(spells);
    }

    fn spell_enemy_target(&self, index: usize, yaw: f32, reach: f32, range: f32) -> (Option<usize>, bool) {
        let p = &self.players[index];
        let from = (p.runner.x, p.runner.z);
        let (dx, dz) = direction(yaw);
        let point = (reach > 0.0).then(|| {
            let clamped = reach.min(range);
            (from.0 + dx * clamped, from.1 + dz * clamped)
        });
        let enemy = self
            .players
            .iter()
            .enumerate()
            .filter(|(other, foe)| {
                *other != index
                    && foe.team != p.team
                    && foe.in_play()
                    && !foe.effects.untouchable()
                    && !self.hidden_from(index, *other)
                    && distance(p, foe) <= range
                    && self.layout().line_clear(from, (foe.runner.x, foe.runner.z))
            })
            .filter_map(|(other, foe)| {
                let (x, z) = (foe.runner.x, foe.runner.z);
                let gap = match point {
                    Some(cursor) => (x - cursor.0).hypot(z - cursor.1),
                    None => {
                        let (ox, oz) = (x - from.0, z - from.1);
                        let dist = ox.hypot(oz);
                        if (ox * dx + oz * dz) / dist.max(0.01) < 0.5 {
                            return None;
                        }
                        dist
                    }
                };
                Some((other, gap))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(other, _)| other);
        let spar = enemy.is_none() && self.time < DRAFT && {
            let bot = &self.spar[usize::from(p.team)];
            (bot.x - from.0).hypot(bot.z - from.1) <= range + 0.6
        };
        (enemy, spar)
    }

    pub(super) fn cast_spell(
        &mut self,
        index: usize,
        slot: u8,
        yaw: f32,
        reach: f32,
        events: &mut Vec<Value>,
    ) -> bool {
        self.cast_spell_inner(index, slot, yaw, reach, false, events)
    }

    /// Executes a Rift Spell already validated by `plan_bot_spells` against the
    /// tick's pre-cast snapshot, so a lower-indexed bot casting Mute cannot
    /// block a higher-indexed bot's simultaneous cast on the same tick.
    pub(super) fn cast_planned_spell(
        &mut self,
        index: usize,
        slot: u8,
        yaw: f32,
        reach: f32,
        events: &mut Vec<Value>,
    ) -> bool {
        self.cast_spell_inner(index, slot, yaw, reach, true, events)
    }

    fn cast_spell_inner(
        &mut self,
        index: usize,
        slot: u8,
        yaw: f32,
        reach: f32,
        planned_same_tick: bool,
        events: &mut Vec<Value>,
    ) -> bool {
        if self.kind != 1 || slot >= 2 {
            return false;
        }
        let gated = (DRAFT..DRAFT + MATCH_HOLD).contains(&self.time);
        if gated {
            return false;
        }
        let p = &self.players[index];
        if p.respawn > 0.0
            || p.stocks == 0
            || p.busy
            || (!p.selected && self.time >= DRAFT)
            || (!planned_same_tick && p.effects.cannot_cast())
            || p.kit.veiled > 0.0
            || p.spell_cd[usize::from(slot)] > 0.0
        {
            return false;
        }
        let yaw = if yaw.is_finite() { yaw } else { p.facing };
        let reach = if reach.is_finite() && reach > 0.0 { reach.min(100.0) } else { 0.0 };
        let id = usize::from(p.spells[usize::from(slot)]).min(RIFT_SPELLS - 1);
        if id == 0 && p.effects.has(EffectKind::Root) {
            return false;
        }
        let seat = p.seat;
        let champ = p.champ;
        let team = p.team;
        let from = (p.runner.x, p.runner.z);
        let level = if p.preview { p.level.max(PREVIEW_LEVEL) } else { p.level };

        match id {
            0 => {
                let travel = if reach > 0.0 { reach.min(SPELL_RANGE[0]) } else { SPELL_RANGE[0] };
                let landing = self.dash_end_for_team(team, from, yaw, travel, true);
                self.cancel_attack(index);
                let p = &mut self.players[index];
                p.kit.travel = None;
                p.runner.x = landing.0;
                p.runner.z = landing.1;
                p.runner.vx = 0.0;
                p.runner.vz = 0.0;
                if matches!(p.orders.current, Some(crate::bout::ArenaOrder::Move { .. })) {
                    p.orders.current = None;
                }
                self.trigger_snowstep_mirage(index, events);
                events.push(json!({
                    "kind": "pet_arena_dash",
                    "seat": seat,
                    "champ": champ,
                    "slot": 5 + slot,
                    "warp": true,
                    "x": from.0,
                    "z": from.1,
                    "target_x": landing.0,
                    "target_z": landing.1,
                }));
            }
            1 => {
                let (enemy, spar) = self.spell_enemy_target(index, yaw, reach, SPELL_RANGE[1]);
                if enemy.is_none() && !spar {
                    return false;
                }
                let total_dmg = 70.0 + 18.0 * f32::from(level);
                if let Some(victim) = enemy {
                    let dps = total_dmg / 4.0;
                    let now = self.time;
                    let v = &mut self.players[victim];
                    v.effects.apply(Effect::new(EffectKind::Burn, Some(seat), TAG_SCORCH, 4.0, dps));
                    v.effects.apply(Effect::new(EffectKind::Wound, Some(seat), TAG_SCORCH, 4.0, 0.0));
                    v.effects.apply(Effect::new(EffectKind::Reveal, Some(seat), TAG_SCORCH, 4.0, 0.0));
                    v.touched.retain(|(other, _)| *other != seat);
                    v.touched.push((seat, now));
                } else if spar {
                    self.burn_spar(index, 4.0);
                    self.damage_spar_bot(usize::from(team), total_dmg);
                }
            }
            2 => {
                let heal_amount = 90.0 + 16.0 * f32::from(level);
                let ally = self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(other, mate)| {
                        *other != index
                            && mate.team == team
                            && mate.in_play()
                            && (mate.runner.x - from.0).hypot(mate.runner.z - from.1) <= SPELL_RANGE[2]
                    })
                    .min_by(|(_, a), (_, b)| {
                        let da = (a.runner.x - from.0).hypot(a.runner.z - from.1);
                        let db = (b.runner.x - from.0).hypot(b.runner.z - from.1);
                        da.total_cmp(&db)
                    })
                    .map(|(other, _)| other);
                for target in std::iter::once(index).chain(ally) {
                    let healed = self.support_heal(index, target, heal_amount);
                    let t = &mut self.players[target];
                    t.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_SPELL, 1.5, 0.25));
                    events.push(json!({
                        "kind": "pet_arena_support",
                        "seat": seat,
                        "target": t.seat,
                        "effect": "mend",
                        "healed": healed,
                        "shielded": 0.0,
                        "x": t.runner.x,
                        "z": t.runner.z,
                    }));
                }
            }
            3 => {
                let shield_amount = 120.0 + 22.0 * f32::from(level);
                let shielded = self.add_shield(index, shield_amount, 2.5, Some(seat), TAG_SPELL);
                events.push(json!({
                    "kind": "pet_arena_support",
                    "seat": seat,
                    "target": seat,
                    "effect": "shield",
                    "healed": 0.0,
                    "shielded": shielded,
                    "x": from.0,
                    "z": from.1,
                }));
            }
            4 => {
                let (enemy, spar) = self.spell_enemy_target(index, yaw, reach, SPELL_RANGE[4]);
                if enemy.is_none() && !spar {
                    return false;
                }
                if let Some(victim) = enemy {
                    self.apply_control(
                        victim,
                        Some(index),
                        TAG_SPELL,
                        Control { kind: EffectKind::Silence, seconds: 1.5, strength: 0.0 },
                        (0.0, 0.0),
                        events,
                    );
                    self.apply_control(
                        victim,
                        Some(index),
                        TAG_SPELL,
                        Control { kind: EffectKind::Slow, seconds: 2.5, strength: 0.30 },
                        (0.0, 0.0),
                        events,
                    );
                    self.apply_control(
                        victim,
                        Some(index),
                        TAG_SPELL,
                        Control { kind: EffectKind::Blunted, seconds: 2.5, strength: 0.30 },
                        (0.0, 0.0),
                        events,
                    );
                    if !self.players[victim].effects.untouchable() {
                        self.players[victim].effects.apply(Effect::new(
                            EffectKind::Mark,
                            Some(seat),
                            TAG_MUTED,
                            2.5,
                            0.30,
                        ));
                    }
                } else if spar {
                    self.silence_spar(index, 1.5);
                    self.slow_spar(index, 2.5);
                    self.blunt_spar(index, 2.5);
                }
            }
            5 => {
                self.cancel_attack(index);
                let was_travel = self.players[index].kit.travel.is_some();
                let p = &mut self.players[index];
                p.kit.casting = None;
                p.kit.travel = None;
                p.recall = 0.0;
                p.effects.apply(Effect::new(
                    EffectKind::Stasis,
                    Some(seat),
                    TAG_FREEZE_STASIS,
                    1.75,
                    0.0,
                ));
                p.kit.freeze_shatter = 1.75;
                if was_travel && self.time >= DRAFT {
                    let at = (self.players[index].runner.x, self.players[index].runner.z);
                    let unwall = if self.layout().in_wall(at.0, at.1, 0.45) {
                        self.layout().walk_target(at)
                    } else {
                        at
                    };
                    let safe = self.paths.keep_out(unwall, unwall);
                    self.players[index].runner.x = safe.0;
                    self.players[index].runner.z = safe.1;
                }
            }
            6 => {
                let at = self.layout().clamp_bounds(self.aim_point(index, yaw, reach, SPELL_RANGE[6]));
                self.add_zone(index, ZoneKind::WinterStorm, at, 4.0, 0.0, 3.5, 0.0);
            }
            7 => {
                let (dx, dz) = direction(yaw);
                let shot_id = self.next_shot_id;
                self.next_shot_id = self.next_shot_id.wrapping_add(1);
                let damage = 45.0 + 8.0 * f32::from(level);
                self.skillshots.push(Skillshot {
                    id: shot_id,
                    owner: index,
                    slot: 5 + slot,
                    rank: 1,
                    x: from.0,
                    z: from.1,
                    vx: dx * 25.0,
                    vz: dz * 25.0,
                    remaining: SPELL_RANGE[7],
                    damage,
                    control: None,
                    radius: 0.5,
                    first_champion: true,
                    lock: None,
                    seen: from,
                    born: self.time,
                    bobber: None,
                    pierce: false,
                    empowered: false,
                    travelled: 0.0,
                    chain_acid: false,
                    chain_smoke: false,
                    spell_ice_line: true,
                    bounces: if self.players[index].has_augment(0, 0) { 1 } else { 0 },
                    ricocheted: false,
                    deflected: false,
                    portal_warped: false,
                    caught_by: None,
                    hit_champs: Vec::new(),
                    hit_pets: Vec::new(),
                    hit_spar: false,
                });
            }
            _ => return false,
        }

        let cd = if self.time < DRAFT {
            SPELL_COOLDOWN[id].min(DRAFT_SPELL_CD_CAP)
        } else {
            SPELL_COOLDOWN[id]
        };
        self.players[index].spell_cd[usize::from(slot)] = cd;
        self.players[index].recall = 0.0;
        self.reveal_actor(index);
        self.face_action(index, yaw);
        let at = (self.players[index].runner.x, self.players[index].runner.z);
        events.push(json!({
            "kind": "pet_arena_spell",
            "seat": seat,
            "slot": slot,
            "spell": SPELL_NAMES[id],
            "id": id,
            "x": at.0,
            "z": at.1,
        }));
        true
    }

    pub(super) fn step_freeze_shatter(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 {
            return;
        }
        for index in 0..self.players.len() {
            if self.players[index].kit.freeze_shatter <= 0.0 {
                continue;
            }
            self.players[index].kit.freeze_shatter =
                (self.players[index].kit.freeze_shatter - dt).max(0.0);
            if self.players[index].kit.freeze_shatter > 0.0
                && self.players[index].effects.has(EffectKind::Stasis)
            {
                continue;
            }
            self.players[index].kit.freeze_shatter = 0.0;
            let p = &self.players[index];
            if p.respawn > 0.0 || p.busy || (!p.selected && self.time >= DRAFT) {
                continue;
            }
            let (seat, champ, team, at) = (p.seat, p.champ, p.team, (p.runner.x, p.runner.z));
            for victim in self.champions_near(team, true, at, SPELL_RANGE[5]) {
                self.apply_control(
                    victim,
                    Some(index),
                    TAG_SPELL,
                    Control { kind: EffectKind::Slow, seconds: 1.5, strength: 0.35 },
                    (0.0, 0.0),
                    events,
                );
            }
            if self.time < DRAFT {
                let spar = &self.spar[usize::from(team)];
                if (spar.x - at.0).hypot(spar.z - at.1) < SPELL_RANGE[5] {
                    self.slow_spar(index, 1.5);
                }
            }
            events.push(json!({
                "kind": "pet_arena_blast",
                "seat": seat,
                "champ": champ,
                "slot": 5,
                "zone": "freeze_shatter",
                "x": at.0,
                "z": at.1,
                "radius": SPELL_RANGE[5],
            }));
        }
    }

    /// Plans Rift Spell casts for one bot without mutating arena state, so
    /// every bot in `bot_shopping` reacts to the same tick snapshot symmetrically.
    pub(super) fn plan_bot_spells(&self, index: usize) -> Vec<(u8, f32, f32)> {
        let mut planned = Vec::new();
        let p = &self.players[index];
        if !p.in_play() || p.effects.cannot_cast() || p.at_fountain {
            return planned;
        }
        let stats = p.stats();
        let hp_ratio = p.hp / stats.health;
        let at = (p.runner.x, p.runner.z);
        let team = p.team;
        let tier = bot_tier(p.skill);
        let spells = p.spells;
        let spell_cd = p.spell_cd;

        let nearest_enemy = self
            .players
            .iter()
            .enumerate()
            .filter(|(other, foe)| {
                foe.team != team
                    && foe.in_play()
                    && !foe.effects.untouchable()
                    && !self.hidden_from(index, *other)
            })
            .min_by(|(_, a), (_, b)| {
                (a.runner.x - at.0)
                    .hypot(a.runner.z - at.1)
                    .total_cmp(&(b.runner.x - at.0).hypot(b.runner.z - at.1))
            })
            .map(|(other, foe)| {
                (
                    other,
                    (foe.runner.x - at.0).hypot(foe.runner.z - at.1),
                    foe.hp / foe.stats().health,
                    (foe.runner.x, foe.runner.z),
                )
            });

        for slot in 0..2u8 {
            if spell_cd[usize::from(slot)] > 0.0 {
                continue;
            }
            let id = spells[usize::from(slot)];
            match id {
                0 => {
                    if let Some((_, dist, enemy_hp, enemy_at)) = nearest_enemy {
                        if hp_ratio < 0.30 && dist < 6.0 {
                            let hut = self.layout().huts[usize::from(team)];
                            let yaw = (hut.0 - at.0).atan2(hut.1 - at.1);
                            planned.push((slot, yaw, SPELL_RANGE[0]));
                        } else if tier != BotTier::Easy
                            && hp_ratio > 0.45
                            && (3.8..9.0).contains(&dist)
                            && enemy_hp < 0.26
                        {
                            let yaw = (enemy_at.0 - at.0).atan2(enemy_at.1 - at.1);
                            planned.push((slot, yaw, dist.min(SPELL_RANGE[0])));
                        }
                    }
                }
                1 => {
                    if let Some((foe_idx, dist, enemy_hp, enemy_at)) = nearest_enemy {
                        let is_healer = matches!(
                            self.players[foe_idx].champ,
                            4 | 8 | GLIMMERBELL | CHINCHIME | AXLBLOOM
                        );
                        if dist <= SPELL_RANGE[1]
                            && self.layout().line_clear(at, enemy_at)
                            && (enemy_hp < 0.52
                                || (is_healer && enemy_hp < 0.72)
                                || (hp_ratio < 0.65 && dist < 5.2))
                        {
                            let yaw = (enemy_at.0 - at.0).atan2(enemy_at.1 - at.1);
                            planned.push((slot, yaw, dist));
                        }
                    }
                }
                2 => {
                    let ally_low = self.players.iter().enumerate().any(|(other, mate)| {
                        other != index
                            && mate.team == team
                            && mate.in_play()
                            && (mate.runner.x - at.0).hypot(mate.runner.z - at.1) <= SPELL_RANGE[2]
                            && mate.hp / mate.stats().health < 0.45
                    });
                    let enemy_close = nearest_enemy.is_some_and(|(_, dist, _, _)| dist < 8.0);
                    if enemy_close && (hp_ratio < 0.50 || ally_low) {
                        planned.push((slot, self.players[index].facing, 0.0));
                    }
                }
                3 => {
                    if hp_ratio < 0.55 && nearest_enemy.is_some_and(|(_, dist, _, _)| dist < 6.5) {
                        planned.push((slot, self.players[index].facing, 0.0));
                    }
                }
                4 => {
                    if let Some((_, dist, enemy_hp, enemy_at)) = nearest_enemy {
                        if dist <= SPELL_RANGE[4]
                            && self.layout().line_clear(at, enemy_at)
                            && (hp_ratio < 0.70 || enemy_hp < 0.60)
                        {
                            let yaw = (enemy_at.0 - at.0).atan2(enemy_at.1 - at.1);
                            planned.push((slot, yaw, dist));
                        }
                    }
                }
                5 => {
                    if hp_ratio < 0.32 && nearest_enemy.is_some_and(|(_, dist, _, _)| dist < 6.0) {
                        planned.push((slot, self.players[index].facing, 0.0));
                    }
                }
                6 => {
                    let clustered: Vec<(f32, f32)> = self
                        .players
                        .iter()
                        .enumerate()
                        .filter(|(other, foe)| {
                            foe.team != team
                                && foe.in_play()
                                && !foe.effects.untouchable()
                                && !self.hidden_from(index, *other)
                                && (foe.runner.x - at.0).hypot(foe.runner.z - at.1) <= SPELL_RANGE[6] + 2.5
                        })
                        .map(|(_, foe)| (foe.runner.x, foe.runner.z))
                        .collect();
                    if clustered.len() >= 2 {
                        let cx = clustered.iter().map(|p| p.0).sum::<f32>() / clustered.len() as f32;
                        let cz = clustered.iter().map(|p| p.1).sum::<f32>() / clustered.len() as f32;
                        let dist = (cx - at.0).hypot(cz - at.1);
                        if dist <= SPELL_RANGE[6] {
                            let yaw = (cx - at.0).atan2(cz - at.1);
                            planned.push((slot, yaw, dist));
                        }
                    }
                }
                7 => {
                    if tier != BotTier::Easy {
                        if let Some((foe_idx, dist, _, enemy_at)) = nearest_enemy {
                            if (3.2..=SPELL_RANGE[7]).contains(&dist)
                                && hp_ratio > 0.42
                                && self.layout().line_clear(at, enemy_at)
                            {
                                let (tx, tz) = if tier == BotTier::Sharp
                                    && !self.players[foe_idx].effects.cannot_move()
                                {
                                    let pace = self.bot_seen_pace(index, foe_idx);
                                    let flight = dist / 18.0;
                                    (enemy_at.0 + pace.0 * flight, enemy_at.1 + pace.1 * flight)
                                } else {
                                    enemy_at
                                };
                                let yaw = (tx - at.0).atan2(tz - at.1);
                                planned.push((slot, yaw, dist));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        planned
    }
}
