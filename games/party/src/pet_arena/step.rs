//! One simulation tick of a match.
use super::*;

/// The warming hut heals, sells and burns intruders within this distance
/// of its middle.
pub const FOUNTAIN_RADIUS: f32 = 6.0;
/// An enemy champion inside a hut loses this share of its maximum health
/// as true damage every `HUT_BURN_SECONDS`.
pub const HUT_BURN_SHARE: f32 = 0.25;
pub const HUT_BURN_SECONDS: f32 = 0.5;
/// A champion is untouchable for this long after coming back.
pub const RESPAWN_GRACE: f32 = 1.0;

const RIDER_TELEGRAPH: f32 = 1.6;
const RIDER_STAGGER: f32 = 0.9;
const RIDER_KNOCK_SPEED: f32 = 11.5;
const RIDER_KNOCK_SECONDS: f32 = 0.28;
const RIDER_SLOW_SECONDS: f32 = 0.45;
const RIDER_SLOW_STRENGTH: f32 = 0.30;
const RIDER_HIT_RADIUS: f32 = 1.35;
const RIDER_LANE_OFFSETS: [f32; 3] = [-0.35, 0.0, 0.35];

fn rider_rand(seed: u64, id: u32, salt: u64) -> f32 {
    let mut v = seed
        ^ u64::from(id).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ salt.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    v = (v ^ (v >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    v ^= v >> 31;
    (v >> 40) as f32 / (1u64 << 24) as f32
}

impl PetArena {
    /// True on Yuletide Market while the alley gates between the flank houses
    /// are closed (opening match hold or while champions are inside a portal duel).
    pub fn house_gates_closed(&self) -> bool {
        if self.kind != 1 || self.map != MapKind::Yuletide {
            return false;
        }
        let match_hold = (DRAFT..DRAFT + MATCH_HOLD).contains(&self.time);
        match_hold || self.side_bout.is_some()
    }
    fn push_out_of_house_gates(&self, at: (f32, f32), margin: f32) -> (f32, f32) {
        let mut out = at;
        for &(x0, x1, z0, z1) in &YULE_HOUSE_GATES {
            let lx = out.0 - (x0 - margin);
            let rx = (x1 + margin) - out.0;
            let lz = out.1 - (z0 - margin);
            let rz = (z1 + margin) - out.1;
            if lx > 0.0 && rx > 0.0 && lz > 0.0 && rz > 0.0 {
                if lx <= rx {
                    out.0 = x0 - margin;
                } else {
                    out.0 = x1 + margin;
                }
            }
        }
        out
    }
}

fn rider_pos_at(rider: &AlpineRider, s: f32) -> (f32, f32) {
    let s = s.clamp(0.0, super::map::YULE_SKI_RUN_LEN);
    let (bx, bz) = super::map::yule_ski_run_point(rider.run, s);
    let (tx, tz) = super::map::yule_ski_run_tangent(rider.run, s);
    let (nx, nz) = (-tz, tx);
    let perp = rider.lane_offset + rider.sway_amp * (s * rider.sway_freq + rider.sway_phase).sin();
    (bx + nx * perp, bz + nz * perp)
}

fn update_rider_kinematics(rider: &mut AlpineRider) {
    let len = super::map::YULE_SKI_RUN_LEN;
    let s = rider.s.clamp(0.0, len);
    let (x, z) = rider_pos_at(rider, s);
    let eps = 0.35;
    let s0 = (s - eps).max(0.0);
    let s1 = (s + eps).min(len);
    let ds = (s1 - s0).max(1.0e-4);
    let p0 = rider_pos_at(rider, s0);
    let p1 = rider_pos_at(rider, s1);
    let vx = (p1.0 - p0.0) / ds * rider.speed;
    let vz = (p1.1 - p0.1) / ds * rider.speed;
    rider.x = x;
    rider.z = z;
    rider.vx = vx;
    rider.vz = vz;
    rider.yaw = vx.atan2(vz);
    let (d0x, d0z) = (x - p0.0, z - p0.1);
    let (d1x, d1z) = (p1.0 - x, p1.1 - z);
    let l0 = d0x.hypot(d0z);
    let l1 = d1x.hypot(d1z);
    if l0 > 1.0e-4 && l1 > 1.0e-4 {
        let cross = (d0x / l0) * (d1z / l1) - (d0z / l0) * (d1x / l1);
        let curv = cross / (0.5 * ds);
        let max_curv = (rider.sway_amp * rider.sway_freq * rider.sway_freq).max(0.04);
        rider.carve = (curv / max_curv).clamp(-1.0, 1.0);
    } else {
        rider.carve = 0.0;
    }
}

impl PetArena {
    /// A knocked champion is carried along by the push. A wall or a
    /// structure ends the movement, and the time left is served as a stun.
    fn step_knock(&mut self, index: usize, dt: f32, events: &mut Vec<Value>) {
        let p = &self.players[index];
        let team = p.team;
        let Some((source, tag, push)) = p.effects.rows().iter()
            .find(|row| row.kind == EffectKind::Knock)
            .map(|row| (row.source, row.tag, row.push)) else { return };
        let before = (p.runner.x, p.runner.z);
        let next = (before.0 + push.0 * dt, before.1 + push.1 * dt);
        let hit_player_wall = self.point_in_enemy_wall(team, next, 0.45);
        let blocked = (self.time >= DRAFT && (self.layout().in_wall(next.0, next.1, 0.45)
            || self.paths.keep_out(next, before) != next))
            || hit_player_wall
            || !self.layout().in_bounds(next);
        if blocked {
            self.players[index].effects.knock_into_wall();
            if (hit_player_wall || self.weather.kind == WeatherKind::DeepFreeze)
                && self.time >= self.players[index].reaction_ready_at
            {
                if let Some(caster_idx) = source.and_then(|s| {
                    self.players.iter().position(|c| c.seat == s && c.team != team)
                }) {
                    self.players[index].reaction_ready_at = self.time + REACTION_ICD_SECONDS;
                    self.trigger_reaction(caster_idx, index, ReactionKind::WallShatter, events);
                }
            }
            if tag == 2 {
                if let Some(seat) = source {
                    if let Some(caster_idx) = self.players.iter()
                        .position(|c| c.seat == seat && c.champ == CRAGBEAVER) {
                        let level = self.players[caster_idx].level;
                        let bonus = 40.0 + 8.0 * f32::from(level);
                        self.apply_control(index, Some(caster_idx), 2, Control {
                            kind: EffectKind::Stun,
                            seconds: WALL_SLAM_STUN,
                            strength: 0.0,
                        }, (0.0, 0.0), events);
                        self.passive_hit(caster_idx, index, bonus, DamageType::Physical, events);
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,
                            "champ":CRAGBEAVER,"slot":2,"zone":"wall_slam",
                            "x":before.0,"z":before.1,"radius":2.0}));
                    }
                }
            }
        } else {
            let p = &mut self.players[index];
            p.runner.x = next.0;
            p.runner.z = next.1;
        }
    }
    /// What the ground does to a champion standing on it: an enemy hut
    /// burns, the frozen stream speeds.
    fn step_ground(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 || self.time < DRAFT { return; }
        let layout = self.layout();
        let weather = self.weather.kind;
        for index in 0..self.players.len() {
            let (in_play, team, px, pz) = {
                let p = &self.players[index];
                (p.in_play(), p.team, p.runner.x, p.runner.z)
            };
            if !in_play { continue; }
            let on_water = self.on_water_or_stream(px, pz);
            let p = &mut self.players[index];
            if !self.short && (layout.on_stream(px, pz) || (on_water && matches!(weather, WeatherKind::DeepFreeze | WeatherKind::Thaw))) {
                let haste = match weather {
                    WeatherKind::DeepFreeze => WEATHER_FREEZE_GLIDE_HASTE,
                    WeatherKind::Thaw => WEATHER_THAW_RIVER_HASTE,
                    _ => GLIDE_HASTE,
                };
                p.effects.apply(Effect::new(EffectKind::Haste, None, TAG_GLIDE, GLIDE_LINGER,
                    haste));
                if weather == WeatherKind::Thaw {
                    let stats = p.stats();
                    Self::heal_one(p, dt * stats.health_regen * WEATHER_THAW_REGEN_BONUS);
                    p.mana = (p.mana + dt * stats.mana_regen * WEATHER_THAW_REGEN_BONUS).min(stats.mana);
                }
            }
            if !layout.at_hut(1 - team, px, pz) {
                p.hut_burn = 0.0;
                continue;
            }
            p.hut_burn -= dt;
            if p.hut_burn > 0.0 { continue; }
            p.hut_burn = HUT_BURN_SECONDS;
            let amount = p.stats().health * HUT_BURN_SHARE;
            self.deal_damage(index, Hit::new(amount, DamageType::True, Origin::Fountain,
                CAST_BASIC), events);
        }
    }
    pub(super) fn step_match(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        if self.result.is_some() {
            return;
        }
        // A Crown has broken: nothing moves while it shatters. The blow that
        // broke it landed after this tick's lesson check, so the lesson looks again.
        if self.ending.is_some() { self.step_lesson(events); }
        if let Some((_, left)) = self.ending.as_mut() {
            *left -= dt.clamp(0.0, 0.1);
            if *left <= 0.0 { self.finish(); }
            return;
        }
        let phantoms = self.players.iter().filter(|p| p.phantom).map(|p| p.seat)
            .collect::<Vec<_>>();
        let filled;
        let inputs = if phantoms.is_empty() { inputs } else {
            let mut all = inputs.to_vec();
            for seat in phantoms {
                let input = self.bot_input(seat, dt);
                all.push((seat, input));
            }
            filled = all;
            &filled[..]
        };
        let dt = dt.clamp(0.0, 0.1);
        self.refresh_paths();
        self.next_commands();
        if self.step_pause(dt, events) { return; }
        if self.side_bout.as_ref().is_some_and(|side| side.party_trial.is_some()) {
            self.side_events(inputs, dt, events);
            return;
        }
        if let Some(left) = self.trial_resume.as_mut() {
            *left = (*left - dt).max(0.0);
            if *left <= 0.0 {
                self.trial_resume = None;
                events.push(json!({"kind": "crownfall_trial_resumed"}));
            }
            return;
        }
        if self.step_global_rewind(dt, events) {
            return;
        }
        self.time_slows.retain_mut(|(_, _, left, _, _)| {
            *left -= dt;
            *left > 0.0
        });
        self.turn = self.turn.wrapping_add(1);
        self.rewind_clock += dt;
        let before = self.time;
        // Out of draft time: a person still choosing plays the champion on
        // their card in the lane they hold, so one idle seat cannot hold the
        // match up.
        if self.kind == 1 && before < DRAFT && before + dt >= DRAFT - 0.01 {
            for index in 0..self.players.len() {
                if self.players[index].selected { continue; }
                if !self.players[index].is_unlocked(self.players[index].champ) {
                    let p = &self.players[index];
                    let fallback = (0..CHAMPIONS.len())
                        .filter(|champion| !self.draft_taken(index, *champion) && p.is_unlocked(*champion))
                        .min_by_key(|champion| !p.position
                            .is_some_and(|position| champion_allowed(position, *champion)))
                        .unwrap_or(ROLE_DEFAULT[p.slot % ROLE_DEFAULT.len()]);
                    Self::set_champion(&mut self.players[index], fallback);
                }
                let p = &mut self.players[index];
                p.selected = true;
                events.push(json!({"kind":"crownfall_auto_pick","seat":p.seat,
                    "champ":p.champ,"position":p.position}));
            }
        }
        self.time = if self.kind == 1 && before < DRAFT {
            self.draft_clock(before, dt, events)
        } else {
            before + dt
        };
        if self.kind == 1 && before < DRAFT && self.time >= DRAFT {
            self.skillshots.clear();
            self.tower_projectiles.clear();
            self.minion_projectiles.clear();
            self.seed_traps.clear();
            self.rewind_history.clear();
            self.rewind_anim = None;
            for p in &mut self.players {
                p.kit.drag_spar = None;
                p.kit.swallow_spar = None;
            }
            self.zones.clear();
            self.walls.clear();
            self.beacons.clear();
            self.riders.clear();
            self.tracks.clear();
            self.weather = WeatherState::new(self.seed, self.short);
            self.rider_cd = 16.0;
            self.minion_wave = MATCH_HOLD;
            let count = self.players.len();
            let layout = self.layout();
            for (index, p) in self.players.iter_mut().enumerate() {
                p.preview = false;
                p.effects.clear();
                p.kit = KitState::default();
                p.bond_ally = None;
                p.recap.clear();
                p.cc_recap.clear();
                p.hp = p.stats().health;
                p.mana = p.stats().mana;
                p.cooldown = [0.0; 4];
                p.spell_cd = [0.0; 2];
                p.beacon_charges = BEACON_START;
                p.beacon_timer = 0.0;
                p.auto_cd = 0.0;
                p.auto_windup = 0.0;
                p.auto_windup_target = None;
                p.auto_backswing = 0.0;
                p.respawn = 0.0;
                p.deflect_left = 0.0;
                p.element_prime = None;
                p.track_last = None;
                p.orders.clear();
                let (x, z) = layout.lane_spawn(index, count, p, self.kind, self.seed);
                p.runner = Runner::at(x, z).with_width(p.width);
                let fwd = layout.team_forward(p.team);
                p.facing = fwd.0.atan2(fwd.1);
            }
        }
        if self.kind == 1 {
            // The draft is played with the stats of the preview level.
            let drafting = self.time < DRAFT;
            for p in self.players.iter_mut().filter(|p| p.preview != drafting) {
                p.preview = drafting;
                let stats = p.stats();
                if drafting {
                    p.hp = stats.health;
                    p.mana = stats.mana;
                } else {
                    p.hp = p.hp.min(stats.health);
                    p.mana = p.mana.min(stats.mana);
                }
            }
            if self.gold_at_eight.is_none() && self.time - DRAFT >= 480.0 {
                self.gold_at_eight = Some([0u8, 1].map(|team| self.players.iter()
                    .filter(|p| p.team == team).map(|p| p.earned).sum()));
            }
            // Bots open on their recommended start as the gates open; a
            // person has until the first waves meet to choose, and is then
            // given the same.
            let crossed = |at: f32| before < at && self.time >= at;
            let (gates, closing) = (crossed(DRAFT + MATCH_HOLD), crossed(DRAFT + OPENING_SHOP));
            if gates || closing {
                for index in 0..self.players.len() {
                    let p = &self.players[index];
                    if p.selected && !p.shopped && (closing || p.is_bot && self.bot_shop_on) {
                        self.give_start(index, events);
                    }
                }
            }
            let minute = ((self.time - DRAFT) / 60.0).floor();
            if self.time >= DRAFT && minute >= 1.0 && self.minutes.len() < minute as usize {
                self.minutes.push(self.players.iter().map(|p| MinuteSample {
                    earned: p.earned, level: p.level,
                    finished: finished_count(&p.items) as u8,
                    slots: p.items.iter().filter(|slot| **slot > 0).count() as u8,
                }).collect());
            }
        }
        if self.kind == 1 && self.time < DRAFT {
            self.draft_same_tick(events);
            let start_gold = self.start_gold();
            let free_boots = self.is_crown_train();
            let max_seat_target = (self.side_size() * 2).saturating_sub(1);
            for index in 0..self.players.len() {
                let p = &mut self.players[index];
                match p.orders.command {
                    Some(ArenaCommand::TradeSeat { seat: target }) => {
                        let seat = p.seat;
                        self.take_seat(seat, usize::from(target).min(max_seat_target), events);
                    }
                    Some(ArenaCommand::DraftUnconfirm) => Self::draft_unconfirm(p, start_gold, free_boots),
                    Some(ArenaCommand::PracticeReset) => Self::practice_reset(p),
                    _ => {}
                }
            }
            for &(seat, input) in inputs {
                if (-1.05..-0.95).contains(&input.pitch) && input.yaw.is_finite() {
                    self.take_seat(
                        seat,
                        input.yaw.round().clamp(0.0, max_seat_target as f32) as usize,
                        events,
                    );
                }
                // A person may take a confirm back until the draft ends.
                if (-1.25..-1.15).contains(&input.pitch) {
                    if let Some(p) = self.players.iter_mut()
                        .find(|p| p.seat == seat && !p.is_bot) {
                        Self::draft_unconfirm(p, start_gold, free_boots);
                    }
                }
            }
        }
        if self.kind == 1 && self.time >= DRAFT {
            for index in 0..self.players.len() {
                let p = &self.players[index];
                let diving = p.selected && p.respawn <= 0.0 && !p.busy
                    && self.towers.iter().any(|tower| tower.team != p.team && tower.hp > 0.0
                        && tower.hp > tower.max_hp * 0.06
                        && (tower.x - p.runner.x).hypot(tower.z - p.runner.z) < TOWER_RANGE
                        && !self.minions.iter().any(|m| m.team == p.team && m.hp > 0.0
                            && (m.x - tower.x).hypot(m.z - tower.z) < TOWER_RANGE));
                if diving && !p.diving { self.uncovered_dives += 1; }
                if diving { self.uncovered_seconds += dt; }
                self.players[index].diving = diving;
            }
        }
        self.step_flow(dt, events);
        self.step_lesson(events);
        self.step_concede(inputs, events);
        self.step_spar(dt, inputs, events);
        self.side_events(inputs, dt, events);
        self.step_rift(dt, events);
        self.step_ground(dt, events);
        self.step_weather(dt, events);
        self.step_crown_train(inputs, dt, events);
        if self.is_market()
            && self.kind == 1
            && self.time >= DRAFT
            && self.starts_in() <= 0.0
            && self.side_bout.is_none()
        {
            self.tick_alpine_riders(dt, events);
        }
        let count = self.players.len();
        let mut order = if self.kind == 1 && count == 4 {
            (0..count).collect::<Vec<_>>()
        } else if self.kind == 1 {
            let mut by_seat = (0..count).collect::<Vec<_>>();
            by_seat.sort_by_key(|&index| self.players[index].seat);
            balanced_step_order(count, self.turn, self.seed)
                .into_iter().map(|position| by_seat[position]).collect()
        } else {
            balanced_step_order(count, self.turn, self.seed)
        };
        if self.kind == 1 && count == 4 {
            let first_team = (self.turn.wrapping_add(self.seed) % 2) as usize;
            let first_role = (self.turn / 2 % 4) as usize;
            order.sort_by_key(|&index| {
                let p = &self.players[index];
                (
                    (p.role + 4 - first_role) % 4,
                    (p.team as usize + 2 - first_team) % 2,
                )
            });
        }
        self.ko_deferred = self.kind == 1;
        if self.is_crown_train() {
            self.train.payload_sprint = [false; 16];
        }
        let layout = self.layout();
        for index in order {
            let input = inputs
                .iter()
                .find(|(seat, _)| *seat == self.players[index].seat)
                .map(|(_, input)| *input)
                .unwrap_or_default();
            // The gates stay shut for a moment after the draft: nobody moves
            // or casts, though a first ability can be unlocked.
            let gated = self.kind == 1 && (DRAFT..DRAFT + MATCH_HOLD).contains(&self.time);
            let input = if gated {
                let rank_up = (-0.45..=-0.05).contains(&input.pitch);
                Input { yaw: input.yaw, pitch: if rank_up { input.pitch } else { 0.0 },
                    ..Default::default() }
            } else { input };
            let open_draft = self.kind == 1
                && self
                    .players
                    .iter()
                    .filter(|other| other.team == self.players[index].team)
                    .count()
                    < layout.team_size;
            let p_pos = (self.players[index].runner.x, self.players[index].runner.z);
            let p_scale = self.enemy_time_scale_at(self.players[index].team, p_pos);
            let p_dt = dt * p_scale;
            let p = &mut self.players[index];
            if gated && !matches!(p.orders.command, Some(ArenaCommand::RankUp { .. }
                | ArenaCommand::PickAugment { .. }
                | ArenaCommand::Buy { .. } | ArenaCommand::Sell { .. } | ArenaCommand::Undo
                | ArenaCommand::SwapSlots { .. })) {
                p.orders.command = None;
            }
            p.arena_target = input.arena_target;
            p.aim_reach = input.reach;
            // Ability & Rift spell cooldowns tick at normal speed even inside Starjelly's time field
            // so opponents retain mobility and defensive outplay windows!
            for cd in &mut p.cooldown {
                *cd = (*cd - dt).max(0.0);
            }
            for cd in &mut p.spell_cd {
                *cd = (*cd - dt).max(0.0);
            }
            for cd in &mut p.kit.alt_cooldown {
                *cd = (*cd - dt).max(0.0);
            }
            p.deflect_left = (p.deflect_left - dt).max(0.0);
            p.auto_carry = if p.auto_cd > 0.0 { (p.auto_cd - p_dt).min(0.0) } else { 0.0 };
            p.auto_cd = (p.auto_cd - p_dt).max(0.0);
            p.lock = (p.lock - dt).max(0.0);
            p.invuln = (p.invuln - dt).max(0.0);
            if p.busy {
                p.orders.clear();
                continue;
            }
            for cd in &mut p.item_cds {
                *cd = (*cd - dt).max(0.0);
            }
            let mut input = if self.kind == 1 && !p.is_bot {
                self.order_input(index, input, dt, gated)
            } else { input };
            if self.kind == 1 && !gated {
                if let Some(taunt_seat) = self.players[index].effects.taunter() {
                    if let Some(ti) = self.players.iter().position(|o| {
                        o.seat == taunt_seat && o.in_play() && !o.effects.untouchable()
                    }) {
                        let (tx, tz) = (self.players[ti].runner.x, self.players[ti].runner.z);
                        let (px, pz) = (self.players[index].runner.x, self.players[index].runner.z);
                        let (dx, dz) = (tx - px, tz - pz);
                        let dist = dx.hypot(dz);
                        let range = self.players[index].stats().range;
                        input.stick = if dist > range * 0.82 && dist > 0.05 {
                            Stick { x: dx / dist, z: dz / dist }
                        } else {
                            Stick::default()
                        };
                        input.yaw = dx.atan2(dz);
                        input.arena_target = Some(ArenaTarget::Champion { seat: taunt_seat });
                        input.fire = false;
                        input.jump = false;
                        input.crouch = false;
                        input.press = None;
                        self.players[index].orders.cast = None;
                        if matches!(self.players[index].orders.current, Some(crate::bout::ArenaOrder::Stop)) {
                            self.players[index].orders.current = None;
                        }
                    } else {
                        self.players[index].effects.remove(EffectKind::Taunt);
                    }
                }
            }
            let p = &mut self.players[index];
            p.arena_target = input.arena_target;
            let command = p.orders.command;
            if let Some(ArenaCommand::Ping { ping, x, z }) = command {
                self.ping(index, ping, f32::from(x) * 0.1, f32::from(z) * 0.1, events);
            }
            let p = &mut self.players[index];
            if self.kind == 1 && self.time < DRAFT && !p.is_bot {
                match command {
                    Some(ArenaCommand::DraftSpells { spells }) => {
                        self.draft_spells(index, spells);
                    }
                    Some(ArenaCommand::DraftSkin { skin }) => {
                        if is_skin_unlocked(p.unlocked_skins.as_deref(), p.champ, skin) {
                            p.skin = skin;
                        }
                    }
                    _ => {}
                }
            }
            let p = &mut self.players[index];
            let drafted = self.time < DRAFT && p.selected && !p.is_bot;
            if self.kind == 1 && drafted {
                match command {
                    Some(ArenaCommand::Buy { item }) if item >= 1 => {
                        self.buy(index, usize::from(item) - 1, events);
                    }
                    Some(ArenaCommand::Sell { slot }) => {
                        self.sell(index, usize::from(slot), events);
                    }
                    Some(ArenaCommand::Undo) => { self.undo(index, events); }
                    Some(ArenaCommand::SwapSlots { from, to }) => {
                        self.swap_slots(index, usize::from(from), usize::from(to));
                    }
                    _ => {}
                }
            }
            let p = &mut self.players[index];
            if self.kind == 1 && self.time >= DRAFT {
                let item_key = (0.45..0.55).contains(&input.pitch);
                let use_item = command == Some(ArenaCommand::UseItem)
                    || item_key && !p.held_item_key;
                p.held_item_key = item_key;
                match command {
                    Some(ArenaCommand::Buy { item }) if item >= 1 => {
                        self.buy(index, usize::from(item) - 1, events);
                    }
                    Some(ArenaCommand::Sell { slot }) => {
                        self.sell(index, usize::from(slot), events);
                    }
                    Some(ArenaCommand::Undo) => { self.undo(index, events); }
                    Some(ArenaCommand::SwapSlots { from, to }) => {
                        self.swap_slots(index, usize::from(from), usize::from(to));
                    }
                    Some(ArenaCommand::UseFlask) => { self.use_flask(index, events); }
                    Some(ArenaCommand::UseManaVial) => { self.use_mana_vial(index, events); }
                    Some(ArenaCommand::UseSlot { slot, yaw, reach }) => {
                        self.use_slot(index, usize::from(slot), yaw, reach, events);
                    }
                    Some(ArenaCommand::UseFieldGadget { x, z }) => {
                        self.use_field_gadget(index, x, z, events);
                    }
                    _ => {}
                }
                if use_item { self.use_active(index, events); }
                // Process ability rank-ups and Lv 6/11/16 kit evolutions BEFORE respawn/recall/stasis
                // `continue` so players can always spend skill points and evolve while dead or backing.
                let p = &mut self.players[index];
                let upgrade = if (-0.45..=-0.05).contains(&input.pitch) {
                    ((-input.pitch * 10.0).round() as u8).min(4)
                } else {
                    0
                };
                let rank_up = match command {
                    Some(ArenaCommand::RankUp { slot }) if slot < 4 => Some(usize::from(slot)),
                    _ if upgrade != 0 && upgrade != p.last_upgrade => Some(upgrade as usize - 1),
                    _ => None,
                };
                if let Some(slot) = rank_up.filter(|_| p.points > 0) {
                    if can_rank_up(slot, p.ranks[slot], p.level) {
                        p.ranks[slot] += 1;
                        p.points -= 1;
                        events.push(json!({"kind":"pet_arena_upgrade","seat":p.seat,
                            "slot":slot,"rank":p.ranks[slot]}));
                    }
                }
                p.last_upgrade = upgrade;
                let pick_aug = match command {
                    Some(ArenaCommand::PickAugment { tier, choice }) => Some((usize::from(tier), choice)),
                    _ => None,
                };
                if p.is_bot {
                    Self::spend_bot_point(p);
                    self.bot_pick_augment(index, events);
                } else if let Some((tier, choice)) = pick_aug {
                    self.pick_augment(index, tier, choice, events);
                }
            }
            let p = &mut self.players[index];
            if p.respawn > 0.0 {
                p.respawn = (p.respawn - dt).max(0.0);
                if p.respawn == 0.0 && p.stocks > 0 {
                    let (x, z) = if self.kind == 1 { layout.fountain_spawn(p.team, p.slot) }
                        else { layout.lane_spawn(index, count, p, self.kind, self.seed) };
                    p.runner = Runner::at(x, z).with_width(p.width);
                    p.hp = p.stats().health;
                    p.mana = p.stats().mana;
                    p.effects.clear();
                    p.recap.clear();
                p.cc_recap.clear();
                    p.damage = 0.0;
                    if self.kind == 1 {
                        p.effects.apply(Effect::timed(EffectKind::Untouchable, RESPAWN_GRACE));
                        p.at_fountain = true;
                    } else {
                        p.invuln = 1.6;
                    }
                    p.height = 0.0;
                    p.vertical_speed = 0.0;
                }
                continue;
            }
            if p.stocks == 0 {
                continue;
            }
            if self.kind == 1 && !p.selected {
                let pick = input.yaw.round().clamp(0.0, (CHAMPIONS.len() - 1) as f32) as usize;
                if input.yaw.is_finite()
                    && input.yaw >= 0.0
                    && input.yaw < CHAMPIONS.len() as f32
                    && (open_draft || !p.is_bot
                        || p.position.is_some_and(|pos| champion_allowed(pos, pick)))
                    && (1.15..1.25).contains(&input.pitch)
                    && p.champ != pick
                {
                    self.switch_champion(index, pick);
                }
                let p = &self.players[index];
                if input.yaw.is_finite()
                    && input.yaw >= 0.0
                    && input.yaw < CHAMPIONS.len() as f32
                    && (open_draft || !p.is_bot
                        || p.position.is_some_and(|pos| champion_allowed(pos, pick)))
                    && (0.95..1.05).contains(&input.pitch)
                {
                    self.draft_confirm(index, pick, events);
                }
                match command {
                    Some(ArenaCommand::DraftPreview { champion }) if usize::from(champion) < CHAMPIONS.len() => {
                        self.switch_champion(index, usize::from(champion));
                    }
                    Some(ArenaCommand::DraftConfirm { champion }) if usize::from(champion) < CHAMPIONS.len() => {
                        self.draft_confirm(index, usize::from(champion), events);
                    }
                    _ => {}
                }
                let p = &mut self.players[index];
                if !p.selected && self.time >= DRAFT {
                    continue;
                }
            }
            let p = &mut self.players[index];
            if self.kind == 1 {
                if self.time >= DRAFT {
                    let at_base = layout.at_hut(p.team, p.runner.x, p.runner.z);
                    // Leaving the fountain is a burst of speed back to the fight.
                    if p.at_fountain && !at_base {
                        p.effects.apply(Effect::timed(EffectKind::HomeRun, HOME_RUN_SECONDS));
                    }
                    p.at_fountain = at_base;
                    if at_base { Self::fountain(p, dt); }
                    let can_recall = !self.map.is_short();
                    let recall_key = can_recall && (0.56..0.64).contains(&input.pitch);
                    let pressed = recall_key && !p.held_recall
                        || (can_recall && command == Some(ArenaCommand::Recall));
                    // Bots, and a seat a bot is minding, hold the key for as
                    // long as they want to recall: a hold of 0.4 s or more
                    // channels while held and stops on release.
                    let was_holding = p.recall_hold >= 0.4;
                    p.recall_hold = if recall_key { p.recall_hold + dt } else { 0.0 };
                    let holding = p.recall_hold >= 0.4;
                    p.held_recall = recall_key;
                    let moving = input.stick.x.hypot(input.stick.z) >= 0.15;
                    if p.recall > 0.0 {
                        let stop = pressed || was_holding && !recall_key;
                        if stop || moving || p.effects.held() > 0.0 || at_base || input.fire
                            || input.jump || input.crouch || input.press.is_some()
                            || p.kit.travel.is_some() || p.kit.casting.is_some()
                            || (0.45..0.55).contains(&input.pitch)
                            || p.orders.cast.is_some()
                            || matches!(command, Some(ArenaCommand::UseItem | ArenaCommand::CastSpell { .. })) {
                            p.recall = 0.0;
                        }
                    } else if (pressed || holding) && !at_base
                        && p.effects.held() <= 0.0 && !moving
                        && p.kit.travel.is_none() && p.kit.casting.is_none() {
                        p.recall = f32::EPSILON;
                    }
                    if p.recall > 0.0 {
                        p.recall += dt;
                        if p.recall >= RECALL_SECONDS {
                            let hut = layout.huts[usize::from(p.team)];
                            p.runner = Runner::at(hut.0, hut.1).with_width(p.width);
                            p.recall = 0.0;
                            p.kit.travel = None;
                            p.kit.casting = None;
                            p.kit.anvil_pos = None;
                            p.auto_windup = 0.0;
                            p.auto_windup_target = None;
                            p.at_fountain = true;
                            events.push(json!({"kind":"crownfall_recall","seat":p.seat,
                                "x":p.runner.x,"z":p.runner.z}));
                        } else {
                            continue;
                        }
                    }
                    if p.effects.has(EffectKind::Stasis) { continue; }
                }
            }
            let knocked = self.kind == 1 && self.players[index].effects.has(EffectKind::Knock);
            if knocked {
                self.step_knock(index, dt, events);
            }
            let travelling = self.kind == 1 && {
                self.step_kit(index, p_dt, events);
                self.step_travel(index, p_dt, events)
            };
            let prev_pos = (self.players[index].runner.x, self.players[index].runner.z);
            let p = &mut self.players[index];
            // A long cast, perch, or Puffguard E spin holds the champion where it stands.
            let planted = travelling || p.kit.roost > 0.0 || p.kit.puff_e_spin_left > 0.0
                || p.kit.casting.is_some_and(|cast| cast.total >= CAST_HOLDS_FROM);
            if if self.kind == 0 { p.lock <= 0.0 } else { !p.effects.cannot_move() && !planted } {
                let before_move = (p.runner.x, p.runner.z);
                if self.kind == 0 {
                    step_runner(&mut p.runner, input.stick, dt, 7.2);
                } else {
                    let stick = input.stick.clamped();
                    let mut speed = p.speed() * p_scale;
                    if self.weather.kind == WeatherKind::Whiteout {
                        let wind_dot = stick.x * self.weather.wind.0 + stick.z * self.weather.wind.1;
                        speed *= 1.0 + wind_dot * WEATHER_WIND_MOVE_BONUS;
                    }
                    // Crown Train Payload Boots: +65% sprint toward the Train when out of combat (>= 3s)
                    // and outside the escort ring (works with free Trail Boots and all Tier-2 Skate upgrades).
                    if !self.short
                        && self.map == MapKind::CrownTrain
                        && self.time >= DRAFT
                        && p.has_boots()
                    {
                        let stick_len = stick.x.hypot(stick.z);
                        let dx = self.train.x - p.runner.x;
                        let dz = self.train.z - p.runner.z;
                        let dist = dx.hypot(dz);
                        let out_of_combat = self.time - p.hurt_at >= TRAIN_BOOTS_COMBAT_DELAY
                            && !p.struck.iter().any(|(_, at)| self.time - *at < TRAIN_BOOTS_COMBAT_DELAY);
                        if stick_len > 0.1
                            && out_of_combat
                            && dist > TRAIN_ESCORT_RADIUS + 2.5
                        {
                            let dot = (stick.x * dx + stick.z * dz) / (stick_len * dist);
                            if dot > 0.25 {
                                speed *= 1.0 + TRAIN_BOOTS_SPRINT;
                                if index < 16 {
                                    self.train.payload_sprint[index] = true;
                                }
                            }
                        }
                    }
                    let target_vx = stick.x * speed;
                    let target_vz = stick.z * speed;
                    let on_rift_pond = self.time >= DRAFT && match self.map {
                        MapKind::Yuletide => super::map::yule_on_rift_pond(p.runner.x, p.runner.z),
                        MapKind::Summit => super::map::summit_on_rift_pond(p.runner.x, p.runner.z),
                        MapKind::Clash | MapKind::Rush | MapKind::CrownTrain => false,
                    };
                    if on_rift_pond {
                        // Crisp skating momentum on the frozen Rift pond: responsive steering
                        // with a tactile ice-glide slide when turning or stopping.
                        let accel = if stick.x.hypot(stick.z) > 0.1 { 6.5 } else { 4.2 };
                        let blend = (dt * accel).min(1.0);
                        p.runner.vx += (target_vx - p.runner.vx) * blend;
                        p.runner.vz += (target_vz - p.runner.vz) * blend;
                    } else {
                        p.runner.vx = target_vx;
                        p.runner.vz = target_vz;
                    }
                    p.runner.x += p.runner.vx * dt;
                    p.runner.z += p.runner.vz * dt;
                    if stick.x.hypot(stick.z) > 0.1 {
                        Self::turn_toward(p, stick.x.atan2(stick.z), dt);
                    }
                }
                let wall_before = layout.wall_overlap(before_move.0, before_move.1, 0.45);
                let wall_after = layout.wall_overlap(p.runner.x, p.runner.z, 0.45);
                if self.kind == 1 && self.time >= DRAFT
                    && wall_after > 0.0 {
                    if wall_before > 0.0 {
                        // Dashes can land inside a wall. Push the fighter to
                        // its nearest edge so later walking cannot trap them.
                        let outside = layout.walk_target((p.runner.x, p.runner.z));
                        p.runner.x = outside.0;
                        p.runner.z = outside.1;
                        p.runner.vx = 0.0;
                        p.runner.vz = 0.0;
                    } else {
                        // A walker pushed against a wall (axis-aligned or 45° diagonal) slides along it.
                        let moved = (p.runner.x, p.runner.z);
                        let dx = moved.0 - before_move.0;
                        let dz = moved.1 - before_move.1;
                        let d_pos = (dx + dz) * 0.5;
                        let d_neg = (dx - dz) * 0.5;
                        let slide = [
                            (moved.0, before_move.1),
                            (before_move.0, moved.1),
                            (before_move.0 + d_pos, before_move.1 + d_pos),
                            (before_move.0 + d_neg, before_move.1 - d_neg),
                        ]
                        .into_iter()
                        .find(|at| layout.wall_overlap(at.0, at.1, 0.45) <= 0.0);
                        let at = slide.unwrap_or(before_move);
                        p.runner.x = at.0;
                        p.runner.z = at.1;
                        p.runner.vx = (at.0 - before_move.0) / dt.max(1.0e-4);
                        p.runner.vz = (at.1 - before_move.1) / dt.max(1.0e-4);
                    }
                }
            } else if self.kind == 1 {
                p.runner.vx = 0.0;
                p.runner.vz = 0.0;
            }
            if self.kind == 1 && self.time >= DRAFT {
                let at = (p.runner.x, p.runner.z);
                let outside = self.paths.keep_out(at, at);
                if outside != at && !layout.in_wall(outside.0, outside.1, 0.45) {
                    p.runner.x = outside.0;
                    p.runner.z = outside.1;
                }
            }
            if self.kind == 1 && !self.walls.is_empty() {
                let (pteam, at) = (self.players[index].team, (self.players[index].runner.x, self.players[index].runner.z));
                if self.point_in_enemy_wall(pteam, at, CHAMPION_RADIUS) {
                    let safe = self.nudge_clear_of_enemy_walls(
                        pteam,
                        at,
                        CHAMPION_RADIUS,
                        self.time >= DRAFT,
                    );
                    let p = &mut self.players[index];
                    p.runner.x = safe.0;
                    p.runner.z = safe.1;
                }
            }
            if self.house_gates_closed() {
                let at = (self.players[index].runner.x, self.players[index].runner.z);
                let pushed = self.push_out_of_house_gates(at, 0.45);
                if pushed != at {
                    let safe = if layout.in_wall(pushed.0, pushed.1, 0.45) {
                        prev_pos
                    } else {
                        pushed
                    };
                    let p = &mut self.players[index];
                    p.runner.x = safe.0;
                    p.runner.z = safe.1;
                    p.runner.vx = 0.0;
                    p.runner.vz = 0.0;
                }
            }
            let p = &mut self.players[index];
            if self.kind == 1 && p.champ == IRONPAW && p.in_play() {
                if let Some((ax, az)) = p.kit.anvil_pos {
                    let (dx, dz) = (ax - p.runner.x, az - p.runner.z);
                    let dist = dx.hypot(dz);
                    if dist > ANVIL_LEASH {
                        p.kit.anvil_pos = None;
                    } else if dist > 0.1 && p.runner.vx.hypot(p.runner.vz) > 0.1
                        && dx * p.runner.vx + dz * p.runner.vz > 0.0 {
                        let seat = p.seat;
                        p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE,
                            ANVIL_HASTE_SECONDS, ANVIL_HASTE));
                    }
                }
            }
            if self.kind == 0 {
                // Allow directional influence (DI) even while briefly hit-stunned so players can recover.
                if p.lock > 0.0 {
                    let di = input.stick.clamped();
                    p.runner.x += di.x * 3.0 * dt;
                    p.runner.z += di.z * 3.0 * dt;
                }
                let old_height = p.height;
                p.vertical_speed -= 14.0 * dt;
                p.height += p.vertical_speed * dt;
                let platform = [(0.0, 4.4), (4.4, -2.2), (-4.4, -2.2)]
                    .iter()
                    .any(|(x, z)| (p.runner.x - x).hypot(p.runner.z - z) < 1.85);
                let ground = if platform && old_height >= 0.84 && p.vertical_speed <= 0.0 {
                    0.85
                } else {
                    0.0
                };
                if p.height <= ground {
                    p.height = ground;
                    p.vertical_speed = 0.0;
                }
                p.runner.x += p.knock_x * dt;
                p.runner.z += p.knock_z * dt;
                let drag = (-3.1 * dt).exp();
                p.knock_x *= drag;
                p.knock_z *= drag;
                if p.runner.x.hypot(p.runner.z) > RING {
                    p.stocks -= 1;
                    p.respawn = if p.stocks > 0 { 1.2 } else { LIMIT };
                    let last_hit = p.last_hit.filter(|from| *from != index);
                    let victim = p.seat;
                    let victim_at = (p.runner.x, p.runner.z);
                    let stocks = p.stocks;
                    p.last_hit = None;
                    if let Some(from) = last_hit {
                        self.players[from].score += 1;
                        events.push(json!({"kind":"pet_ring_ko","seat":self.players[from].seat,
                            "victim":victim,"stocks":stocks,"x":victim_at.0,"z":victim_at.1}));
                    }
                    continue;
                }
                self.brawl_action(index, input, dt, events);
            } else {
                if self.time < DRAFT {
                    if self.map.is_yule_valley() {
                        let home = layout.rift_pos;
                        p.runner.x = p.runner.x.clamp(home.0 - 11.0, home.0 + 11.0);
                        p.runner.z = p.runner.z.clamp(home.1 - 11.0, home.1 + 11.0);
                    } else if self.map == MapKind::CrownTrain {
                        let home = if p.team == 0 { -62.0 } else { 62.0 };
                        p.runner.x = p.runner.x.clamp(home - 11.0, home + 11.0);
                        p.runner.z = p.runner.z.clamp(-12.0, 12.0);
                    } else if self.short {
                        let home = if p.team == 0 { -54.0 } else { 54.0 };
                        p.runner.x = p.runner.x.clamp(home - 11.0, home + 11.0);
                        p.runner.z = p.runner.z.clamp(-10.0, 10.0);
                    } else {
                        let home = if p.team == 0 { -36.0 } else { 36.0 };
                        p.runner.x = p.runner.x.clamp(home - 9.0, home + 9.0);
                        p.runner.z = p.runner.z.clamp(-9.0, 9.0);
                    }
                }
                (p.runner.x, p.runner.z) = layout.clamp_bounds((p.runner.x, p.runner.z));
                let w = input.jump && !p.held_w;
                let e = input.crouch && !p.held_e;
                p.held_w = input.jump;
                p.held_e = input.crouch;
                let mut casted = false;
                self.step_casting(index, dt, events);
                let is_human = !self.players[index].is_bot;
                let fresh_cast = self.players[index].orders.cast.take();
                let fresh_spell = match self.players[index].orders.command {
                    Some(ArenaCommand::CastSpell { slot, yaw, reach }) => Some((slot, yaw, reach)),
                    _ => None,
                };
                if fresh_cast.is_some() || fresh_spell.is_some() {
                    self.players[index].orders.clear_buffer();
                }
                if let Some(cast) = fresh_cast {
                    if cast.slot == SUMMON_CMD_SLOT {
                        self.command_summons(index, (cast.x, cast.z), events);
                    } else if cast.slot == BEACON_SLOT {
                        casted |= self.place_beacon(index, cast.x, cast.z, events);
                    } else {
                        let (yaw, reach) = self.cast_aim(index, cast);
                        self.players[index].aim_reach = reach;
                        self.players[index].aim_end = cast.to_x.zip(cast.to_z);
                        let ok = self.begin_cast(index, usize::from(cast.slot), yaw, events);
                        casted |= ok;
                        if !ok && is_human && !gated && cast.slot < 4
                            && !matches!(
                                self.cast_block(index, usize::from(cast.slot)),
                                Some("down" | "locked")
                            )
                        {
                            self.players[index].orders.buffer_cast(cast);
                        }
                    }
                }
                if input.fire { casted |= self.begin_cast(index, 0, input.yaw, events); }
                if w { casted |= self.begin_cast(index, 1, input.yaw, events); }
                if e { casted |= self.begin_cast(index, 2, input.yaw, events); }
                if input.press.is_some() {
                    casted |= self.begin_cast(index, 3, input.yaw, events);
                }
                if let Some((slot, yaw, reach)) = fresh_spell {
                    if !gated {
                        let ok = self.cast_spell(index, slot, yaw, reach, events);
                        casted |= ok;
                        if !ok && is_human && slot < 2 {
                            let p = &self.players[index];
                            if p.respawn <= 0.0 && p.stocks > 0 && !p.busy
                                && (p.selected || self.time < DRAFT)
                            {
                                self.players[index].orders.buffer_spell(slot, yaw, reach);
                            }
                        }
                    }
                } else if fresh_cast.is_none() && is_human && !gated {
                    if let Some((buffered, ttl)) = self.players[index].orders.take_buffered() {
                        let ok = match buffered {
                            orders::BufferedInput::Cast(cast) => {
                                let (yaw, reach) = self.cast_aim(index, cast);
                                self.players[index].aim_reach = reach;
                                self.players[index].aim_end = cast.to_x.zip(cast.to_z);
                                self.begin_cast(index, usize::from(cast.slot), yaw, events)
                            }
                            orders::BufferedInput::Spell { slot, yaw, reach } => {
                                self.cast_spell(index, slot, yaw, reach, events)
                            }
                        };
                        if ok {
                            casted = true;
                        } else {
                            let next_ttl = ttl - dt;
                            let keep = next_ttl > 0.0 && match buffered {
                                orders::BufferedInput::Cast(cast) => !matches!(
                                    self.cast_block(index, usize::from(cast.slot)),
                                    Some("down" | "locked")
                                ),
                                orders::BufferedInput::Spell { .. } => {
                                    let p = &self.players[index];
                                    p.respawn <= 0.0 && p.stocks > 0 && !p.busy
                                }
                            };
                            if keep {
                                self.players[index].orders.put_buffered(buffered, next_ttl);
                            }
                        }
                    }
                }
                if casted { self.players[index].bot_cast_at = self.time; }
                // Casting abilities never cancels or resets an in-progress auto-attack.
                self.step_auto(index, input.stick.x.hypot(input.stick.z) > 0.1, p_dt, events);
            }
        }
        self.ko_deferred = false;
        self.step_lantern_grabs(events);
        self.step_drag_and_swallow(dt, events);
        self.flush_knock_outs(events);
        self.step_skillshots(dt, events);
        self.step_traps(dt, events);
        self.step_zones(dt, events);
        self.step_walls(dt);
        self.step_minions(dt, events);
        self.step_camps(dt, events);
        self.step_pet_quills(dt);
        self.separate_units(dt);
        self.creatures_hold_ground();
        for p in &mut self.players {
            if p.respawn <= 0.0 && !p.busy {
                (p.runner.x, p.runner.z) = layout.clamp_bounds((p.runner.x, p.runner.z));
            }
        }
        self.step_tracks(dt);
        self.step_towers(dt, events);
        if self.kind == 1 {
            let now = self.time;
            for p in &mut self.players {
                if p.respawn <= 0.0 && !p.busy && (p.selected || now < DRAFT) {
                    let stats = p.stats();
                    p.mana = if now < DRAFT { stats.mana } else { (p.mana + dt * stats.mana_regen).min(stats.mana) };
                    Self::heal_one(p, dt * stats.health_regen);
                    if p.champ == AXLBLOOM {
                        let missing = (1.0 - p.hp / stats.health.max(1.0)).clamp(0.0, 1.0);
                        Self::heal_one(p, dt * stats.health_regen * 0.32 * missing);
                    }
                }
            }
            self.step_effects(dt, events);
            self.step_freeze_shatter(dt, events);
            self.step_beacons(dt);
            self.step_items(dt);
            self.bot_shopping(events);
            self.record_rewind_frame();
        }
        if self.kind == 1 {
            if let Some(fallen) = self.crown_hp.iter().position(|&hp| hp <= 0.0) {
                self.ending = Some((fallen as u8, CROWN_FALL_SECONDS));
                let crown = self.layout().crowns[fallen];
                events.push(json!({"kind":"crownfall_crown_fallen","team":fallen,
                    "seconds":CROWN_FALL_SECONDS,
                    "x":crown.0,"z":crown.1}));
                return;
            }
        }
        if self.kind == 0
            && (self.time >= self.limit()
                || self.players.iter().filter(|p| p.stocks > 0).count() <= 1
                    && self.players.len() > 1)
        {
            self.finish();
        }
    }
    fn spawn_alpine_wave(&mut self) {
        let base_id = self.next_rider_id;
        let first_idx = ((rider_rand(self.seed, base_id, 1) * 3.0) as usize).min(2);
        let second_shift = if rider_rand(self.seed, base_id, 2) < 0.5 { 1 } else { 2 };
        let second_idx = (first_idx + second_shift) % 3;
        let run0_first = rider_rand(self.seed, base_id, 3) < 0.5;
        let specs = if run0_first {
            [
                (0u8, false, RIDER_LANE_OFFSETS[first_idx], RIDER_TELEGRAPH),
                (1u8, true, RIDER_LANE_OFFSETS[second_idx], RIDER_TELEGRAPH + RIDER_STAGGER),
            ]
        } else {
            [
                (1u8, true, RIDER_LANE_OFFSETS[first_idx], RIDER_TELEGRAPH),
                (0u8, false, RIDER_LANE_OFFSETS[second_idx], RIDER_TELEGRAPH + RIDER_STAGGER),
            ]
        };
        for (run, boarder, lane_offset, telegraph) in specs {
            let id = self.next_rider_id;
            self.next_rider_id = self.next_rider_id.wrapping_add(1).max(1);
            let speed = 14.0 + 2.5 * rider_rand(self.seed, id, 4);
            let r_amp = rider_rand(self.seed, id, 5);
            let r_freq = rider_rand(self.seed, id, 6);
            let r_phase = rider_rand(self.seed, id, 7);
            let mut rider = AlpineRider {
                id,
                run,
                boarder,
                s: 0.0,
                telegraph,
                lane_offset,
                sway_amp: 0.55 + 0.30 * r_amp,
                sway_freq: if boarder { 0.16 + 0.06 * r_freq } else { 0.20 + 0.08 * r_freq },
                sway_phase: r_phase * std::f32::consts::TAU,
                speed,
                x: 0.0,
                z: 0.0,
                vx: 0.0,
                vz: 0.0,
                yaw: 0.0,
                carve: 0.0,
                hit_seats: Vec::new(),
            };
            update_rider_kinematics(&mut rider);
            self.riders.push(rider);
        }
        self.rider_cd = 15.0 + 4.0 * rider_rand(self.seed, self.next_rider_id, 9);
    }
    pub(super) fn tick_alpine_riders(&mut self, dt: f32, events: &mut Vec<Value>) {
        self.rider_cd -= dt;
        if self.rider_cd <= 0.0 {
            self.spawn_alpine_wave();
        }
        let mut riders = std::mem::take(&mut self.riders);
        for rider in &mut riders {
            if rider.telegraph > 0.0 {
                rider.telegraph = (rider.telegraph - dt).max(0.0);
                rider.s = 0.0;
                update_rider_kinematics(rider);
                continue;
            }
            rider.s += rider.speed * dt;
            update_rider_kinematics(rider);
            if rider.s >= super::map::YULE_SKI_RUN_LEN {
                continue;
            }
            for index in 0..self.players.len() {
                let (seat, px, pz, width, level, can_hit) = {
                    let p = &self.players[index];
                    (
                        p.seat,
                        p.runner.x,
                        p.runner.z,
                        p.width,
                        p.level,
                        p.in_play() && p.hp > 0.0 && !p.effects.untouchable(),
                    )
                };
                if !can_hit || rider.hit_seats.contains(&seat) {
                    continue;
                }
                if (px - rider.x).hypot(pz - rider.z) >= RIDER_HIT_RADIUS + width * 0.4 {
                    continue;
                }
                rider.hit_seats.push(seat);
                let spd = rider.vx.hypot(rider.vz).max(0.01);
                let (fx, fz) = (rider.vx / spd, rider.vz / spd);
                let (rx, rz) = (-fz, fx);
                let side = if (px - rider.x) * rx + (pz - rider.z) * rz >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let (kx, kz) = (side * rx + 0.35 * fx, side * rz + 0.35 * fz);
                let klen = kx.hypot(kz).max(0.01);
                let push = (kx / klen * RIDER_KNOCK_SPEED, kz / klen * RIDER_KNOCK_SPEED);
                self.apply_control(
                    index,
                    None,
                    TAG_MAP,
                    Control {
                        kind: EffectKind::Knock,
                        seconds: RIDER_KNOCK_SECONDS,
                        strength: 0.0,
                    },
                    push,
                    events,
                );
                self.apply_control(
                    index,
                    None,
                    TAG_MAP,
                    Control {
                        kind: EffectKind::Slow,
                        seconds: RIDER_SLOW_SECONDS,
                        strength: RIDER_SLOW_STRENGTH,
                    },
                    (0.0, 0.0),
                    events,
                );
                let chip = 55.0 + 5.0 * f32::from(level);
                self.deal_damage(
                    index,
                    Hit::new(chip, DamageType::Physical, Origin::Creature, CAST_BASIC),
                    events,
                );
                events.push(json!({
                    "kind": "alpine_rider_hit",
                    "seat": seat,
                    "rider_id": rider.id,
                    "boarder": rider.boarder,
                    "x": px,
                    "z": pz,
                }));
            }
        }
        riders.retain(|r| r.s < super::map::YULE_SKI_RUN_LEN);
        self.riders = riders;
    }
    /// Lets allied champions grab Glimmerbell's Moonbeam Rescue Lantern (by right-clicking
    /// near it, or automatically for low-HP retreating bots) to zip directly to Glimmerbell
    /// with a rescue shield.
    fn step_lantern_grabs(&mut self, events: &mut Vec<Value>) {
        if self.kind != 1 { return; }
        let mut consumed = Vec::new();
        for zi in 0..self.zones.len() {
            let z = &self.zones[zi];
            if z.kind != ZoneKind::Moonbeam || z.left <= 0.0 { continue; }
            let owner = z.owner;
            if owner >= self.players.len() || !self.players[owner].in_play() { continue; }
            let (team, owner_seat) = (self.players[owner].team, self.players[owner].seat);
            let owner_pos = (self.players[owner].runner.x, self.players[owner].runner.z);
            let owner_stats = self.players[owner].stats();
            let (zx, zz, rank) = (z.x, z.z, z.rank);
            let home = self.layout().huts[usize::from(team)];
            let owner_home_dist = (owner_pos.0 - home.0).hypot(owner_pos.1 - home.1);
            let mut grabber = None;
            for ai in 0..self.players.len() {
                if ai == owner { continue; }
                let a = &self.players[ai];
                if a.team != team || !a.in_play() || a.effects.cannot_move()
                    || a.kit.travel.is_some() || a.kit.swallowed_by.is_some()
                {
                    continue;
                }
                let dist_to_lantern = (a.runner.x - zx).hypot(a.runner.z - zz);
                let dist_to_owner = (a.runner.x - owner_pos.0).hypot(a.runner.z - owner_pos.1);
                if dist_to_owner < 2.2 || dist_to_owner > 18.0 { continue; }
                let clicked_lantern = matches!(a.orders.current, Some(crate::bout::ArenaOrder::Move { x, z })
                    if (x - zx).hypot(z - zz) <= 2.4) && dist_to_lantern <= 3.8;
                let bot_rescue = a.is_bot
                    && dist_to_lantern <= 2.6
                    && (a.hp / a.stats().health.max(1.0)) < 0.58
                    && owner_home_dist + 2.0 < (a.runner.x - home.0).hypot(a.runner.z - home.1);
                if clicked_lantern || bot_rescue {
                    grabber = Some(ai);
                    break;
                }
            }
            if let Some(ai) = grabber {
                consumed.push(zi);
                let from = (self.players[ai].runner.x, self.players[ai].runner.z);
                let to_yaw = (owner_pos.0 - from.0).atan2(owner_pos.1 - from.1);
                let gap = (owner_pos.0 - from.0).hypot(owner_pos.1 - from.1);
                let landing = self.dash_end(from, to_yaw, (gap - 0.8).max(0.2), true);
                let shield = 85.0 + 30.0 * f32::from(rank.saturating_sub(1)) + 0.40 * owner_stats.spell;
                self.support_shield(owner, ai, shield, 3.0, 2);
                self.players[ai].orders.clear();
                self.players[ai].kit.travel = Some(Travel {
                    slot: Self::TRAVEL_LANTERN_ZIP,
                    from,
                    to: landing,
                    left: 0.35,
                    total: 0.35,
                    raw: 0.0,
                    target: Some(owner_seat),
                });
                let ally_seat = self.players[ai].seat;
                events.push(json!({"kind":"pet_arena_dash","seat":ally_seat,"champ":GLIMMERBELL,
                    "slot":2,"x":from.0,"z":from.1,"target_x":landing.0,"target_z":landing.1}));
                events.push(json!({"kind":"pet_arena_support","seat":owner_seat,
                    "target":ally_seat,"effect":"lantern_grab","healed":0.0,"shielded":shield,
                    "x":from.0,"z":from.1}));
            }
        }
        for zi in consumed.into_iter().rev() {
            self.zones.remove(zi);
        }
    }
    /// Ticks Cinderclaw's 1.2s continuous claw haul and Miretoad's belly swallow.
    fn step_drag_and_swallow(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 { return; }
        let playing = self.time >= DRAFT;
        let layout = self.layout();
        for i in 0..self.players.len() {
            if let Some((victim, mut left)) = self.players[i].kit.drag_victim {
                left -= dt;
                let active = left > 0.0
                    && victim < self.players.len()
                    && self.players[i].respawn <= 0.0
                    && !self.players[i].busy
                    && self.players[i].effects.held() <= 0.0
                    && self.players[victim].respawn <= 0.0
                    && !self.players[victim].busy
                    && !self.players[victim].effects.untouchable();
                if !active {
                    self.players[i].kit.drag_victim = None;
                    if self.players[i].champ == RUMBLEHORN && victim < self.players.len()
                        && self.players[victim].in_play()
                    {
                        // Marrow E (Tug-of-War): jaw-snap bleed on leash end!
                        let seat = self.players[i].seat;
                        let bleed_total = 48.0 + 0.45 * self.players[i].stats().attack;
                        let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                        self.players[victim].effects.apply(Effect::new(
                            EffectKind::Burn, Some(seat), 2, 3.0, bleed_total / 3.0,
                        ));
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RUMBLEHORN,
                            "slot":2,"zone":"tug_snap","x":vp.0,"z":vp.1,"radius":1.8}));
                    }
                } else {
                    self.players[victim].orders.clear();
                    self.players[victim].runner.vx = 0.0;
                    self.players[victim].runner.vz = 0.0;
                    let cpos = (self.players[i].runner.x, self.players[i].runner.z);
                    let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vpos.0 - cpos.0, vpos.1 - cpos.1);
                    let gap = ox.hypot(oz);
                    let max_leash = if self.players[i].champ == RUMBLEHORN { 4.8 } else { 9.5 };
                    if gap > max_leash {
                        self.players[i].kit.drag_victim = None;
                        if self.players[i].champ == RUMBLEHORN {
                            // Marrow E (Tug-of-War): breaking the leash snaps jaws shut for heavy 3s bleed!
                            let seat = self.players[i].seat;
                            let bleed_total = 48.0 + 0.45 * self.players[i].stats().attack;
                            self.players[victim].effects.apply(Effect::new(
                                EffectKind::Burn, Some(seat), 2, 3.0, bleed_total / 3.0,
                            ));
                            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RUMBLEHORN,
                                "slot":2,"zone":"tug_snap","x":vpos.0,"z":vpos.1,"radius":1.8}));
                        }
                    } else {
                        let is_marrow = self.players[i].champ == RUMBLEHORN;
                        if is_marrow && gap > 0.05 {
                            // Keep Marrow's jaws locked facing straight at the clamped victim while backpedaling!
                            self.players[i].facing = ox.atan2(oz);
                        }
                        let prev_beat = ((left + dt) / 0.22).floor() as i32;
                        let cur_beat = (left / 0.22).floor() as i32;
                        let yank_beat = is_marrow && cur_beat != prev_beat && left > 0.08;
                        if gap > 1.45 || yank_beat {
                            let leash = if yank_beat { 1.32 } else { 1.45 };
                            let (nx, nz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (1.0, 0.0) };
                            let side = if cur_beat % 2 == 0 { 1.0 } else { -1.0 };
                            let yank_lat = if yank_beat { 0.30 * side } else { 0.0 };
                            let base_dist = if yank_beat { gap.min(leash) } else { leash };
                            let target = (
                                cpos.0 + nx * base_dist + (-nz) * yank_lat,
                                cpos.1 + nz * base_dist + nx * yank_lat,
                            );
                            let pull = (target.0 - vpos.0).hypot(target.1 - vpos.1);
                            let steps = (pull / 0.25).ceil().max(1.0) as usize;
                            let mut at = vpos;
                            for step in 1..=steps {
                                let t = step as f32 / steps as f32;
                                let next = (vpos.0 + (target.0 - vpos.0) * t, vpos.1 + (target.1 - vpos.1) * t);
                                if playing && (layout.in_wall(next.0, next.1, 0.45) || !layout.in_bounds(next)) {
                                    break;
                                }
                                at = if playing { self.paths.keep_out(next, at) } else { next };
                            }
                            self.players[victim].runner.x = at.0;
                            self.players[victim].runner.z = at.1;
                        }
                        if yank_beat {
                            let seat = self.players[i].seat;
                            let vx = self.players[victim].runner.x;
                            let vz = self.players[victim].runner.z;
                            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RUMBLEHORN,
                                "slot":2,"zone":"tug_yank","from_x":cpos.0,"from_z":cpos.1,
                                "x":vx,"z":vz,"radius":1.6}));
                        }
                        self.players[i].kit.drag_victim = Some((victim, left));
                    }
                }
            }
            if let Some((victim, is_ally, mut left, raw_damage, soggy_bite)) =
                self.players[i].kit.swallow_victim
            {
                left -= dt;
                let still_holding = left > 0.0
                    && victim < self.players.len()
                    && self.players[i].in_play()
                    && self.players[victim].in_play();
                if !still_holding {
                    let yaw = self.players[i].facing;
                    self.release_swallow(i, yaw, events);
                } else {
                    let (mx, mz) = (self.players[i].runner.x, self.players[i].runner.z);
                    self.players[victim].runner.x = mx;
                    self.players[victim].runner.z = mz;
                    self.players[victim].runner.vx = 0.0;
                    self.players[victim].runner.vz = 0.0;
                    self.players[victim].orders.clear();
                    self.players[i].kit.swallow_victim =
                        Some((victim, is_ally, left, raw_damage, soggy_bite));
                }
            }
            if let Some((team, mut left)) = self.players[i].kit.drag_spar {
                left -= dt;
                if left <= 0.0 || self.time >= DRAFT || self.players[i].respawn > 0.0 || self.players[i].busy {
                    self.players[i].kit.drag_spar = None;
                    if self.players[i].champ == RUMBLEHORN && self.time < DRAFT {
                        let seat = self.players[i].seat;
                        let (sx, sz) = (self.spar[team].x, self.spar[team].z);
                        self.burn_spar(i, 3.0);
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RUMBLEHORN,
                            "slot":2,"zone":"tug_snap","x":sx,"z":sz,"radius":1.9}));
                    }
                } else {
                    let is_marrow = self.players[i].champ == RUMBLEHORN;
                    let prev_beat = ((left + dt) / 0.22).floor() as i32;
                    let cur_beat = (left / 0.22).floor() as i32;
                    let yank_beat = is_marrow && cur_beat != prev_beat && left > 0.08;
                    let cpos = (self.players[i].runner.x, self.players[i].runner.z);
                    let spos = (self.spar[team].x, self.spar[team].z);
                    let (ox, oz) = (spos.0 - cpos.0, spos.1 - cpos.1);
                    let gap = ox.hypot(oz);
                    if is_marrow && gap > 0.05 {
                        // Keep Marrow's jaws locked facing straight at the clamped spar bot while pulling back!
                        self.players[i].facing = ox.atan2(oz);
                    }
                    if gap > 1.45 || yank_beat {
                        let (nx, nz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (1.0, 0.0) };
                        let side = if cur_beat % 2 == 0 { 1.0 } else { -1.0 };
                        let yank_lat = if yank_beat { 0.30 * side } else { 0.0 };
                        let base_dist = if yank_beat { gap.min(1.32) } else { 1.45 };
                        let target = layout.clamp_bounds((
                            cpos.0 + nx * base_dist + (-nz) * yank_lat,
                            cpos.1 + nz * base_dist + nx * yank_lat,
                        ));
                        self.spar[team].x = target.0;
                        self.spar[team].z = target.1;
                        self.spar[team].knock_left = 0.0;
                    }
                    if yank_beat {
                        let seat = self.players[i].seat;
                        let (sx, sz) = (self.spar[team].x, self.spar[team].z);
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RUMBLEHORN,
                            "slot":2,"zone":"tug_yank","from_x":cpos.0,"from_z":cpos.1,
                            "x":sx,"z":sz,"radius":1.6}));
                    }
                    self.players[i].kit.drag_spar = Some((team, left));
                }
            }
            if let Some((team, mut left, raw_damage)) = self.players[i].kit.swallow_spar {
                left -= dt;
                if left <= 0.0 || self.time >= DRAFT || self.players[i].respawn > 0.0 || self.players[i].busy {
                    let yaw = self.players[i].facing;
                    self.release_swallow_spar(i, yaw, events);
                } else {
                    let (mx, mz) = (self.players[i].runner.x, self.players[i].runner.z);
                    self.spar[team].x = mx;
                    self.spar[team].z = mz;
                    self.spar[team].knock_left = 0.0;
                    self.players[i].kit.swallow_spar = Some((team, left, raw_damage));
                }
            }
        }
    }
    pub(super) fn capture_rewind_frame(&self) -> RewindFrame {
        let fighters = self.players.iter().map(|p| RewindFighter {
            seat: p.seat,
            x: p.runner.x,
            z: p.runner.z,
            facing: p.facing,
            hp: p.hp,
            mana: p.mana,
            respawn: p.respawn,
            deaths: p.deaths,
            deaths_in_row: p.deaths_in_row,
            assists: p.assists,
            streak: p.streak,
            earned: p.earned,
            level: p.level,
            xp: p.xp,
            score: p.score,
            effects: p.effects.clone(),
        }).collect();
        RewindFrame {
            time: self.rewind_clock,
            team_score: self.team_score,
            fighters,
            spar: [
                (self.spar[0].x, self.spar[0].z, self.spar[0].hp),
                (self.spar[1].x, self.spar[1].z, self.spar[1].hp),
            ],
        }
    }
    /// Captures a lightweight combat state snapshot every 0.05 s (20 Hz) for Clockowl's
    /// 2.0 s global slow-motion Rewind ultimate (`Midnight Toll`).
    fn record_rewind_frame(&mut self) {
        if self.kind != 1
            || self.rewind_anim.is_some()
            || !self.players.iter().any(|p| p.champ == CLOCKOWL)
        {
            return;
        }
        if self.rewind_clock - self.rewind_sample_at < 0.048 {
            return;
        }
        self.rewind_sample_at = self.rewind_clock;
        let frame = self.capture_rewind_frame();
        self.rewind_history.push(frame);
        if self.rewind_history.len() > 48 {
            let excess = self.rewind_history.len() - 48;
            self.rewind_history.drain(0..excess);
        }
    }
    /// Starts Clockowl's global 2.0 s whole-game slow-motion rewind animation back through
    /// recorded frames to ~2.0 s ago (reviving recent deaths; other players' cooldowns do not reset).
    pub(super) fn trigger_global_rewind(&mut self, caster_index: usize, events: &mut Vec<Value>) {
        if self.kind != 1 || self.rewind_clock < self.rewind_lockout_until {
            return;
        }
        if self.rewind_history.is_empty() {
            return;
        }
        let target_time = self.rewind_clock - GLOBAL_REWIND_SECONDS;
        let target_idx = self.rewind_history.iter()
            .rposition(|f| f.time <= target_time)
            .unwrap_or(0);
        let mut frames = self.rewind_history[target_idx..].to_vec();
        frames.push(self.capture_rewind_frame());
        frames.reverse();
        let seat = self.players[caster_index].seat;
        let team = self.players[caster_index].team;
        let origin = (self.players[caster_index].runner.x, self.players[caster_index].runner.z);
        // Only rewind living champions within REWIND_LOCAL_RADIUS (16 u) of Vesper (never reviving dead champs).
        let affected_seats: Vec<u8> = self.players.iter()
            .filter(|p| p.in_play()
                && (p.seat == seat
                    || (p.runner.x - origin.0).hypot(p.runner.z - origin.1) <= REWIND_LOCAL_RADIUS))
            .map(|p| p.seat)
            .collect();
        self.skillshots.retain(|s| (s.x - origin.0).hypot(s.z - origin.1) > REWIND_LOCAL_RADIUS);
        self.tower_projectiles.retain(|s| (s.x - origin.0).hypot(s.z - origin.1) > REWIND_LOCAL_RADIUS);
        let minions_ref = &self.minions;
        self.minion_projectiles.retain(|s| {
            minions_ref
                .iter()
                .find(|m| m.id == s.0)
                .is_none_or(|m| (m.x - origin.0).hypot(m.z - origin.1) > REWIND_LOCAL_RADIUS)
        });
        self.rewind_lockout_until = self.rewind_clock + if self.time < DRAFT { 0.8 } else { 3.0 };
        self.rewind_anim = Some(RewindAnim {
            caster_seat: seat,
            caster_team: team,
            left: GLOBAL_REWIND_ANIM,
            total: GLOBAL_REWIND_ANIM,
            affected_seats,
            frames,
        });
        events.push(json!({
            "kind": "crownfall_rewind",
            "seat": seat,
            "team": team,
            "seconds": GLOBAL_REWIND_SECONDS,
            "anim": GLOBAL_REWIND_ANIM,
        }));
    }
    /// Steps an active Clockowl global rewind animation; returns true while rewinding
    /// so normal combat pauses cleanly during the 1.25 s slow-motion reverse playback.
    fn step_global_rewind(&mut self, dt: f32, events: &mut Vec<Value>) -> bool {
        let Some(mut anim) = self.rewind_anim.take() else { return false };
        anim.left = (anim.left - dt).max(0.0);
        let progress = (1.0 - anim.left / anim.total.max(0.01)).clamp(0.0, 1.0);
        let smooth = progress * progress * (3.0 - 2.0 * progress);
        let u = 0.72 * progress + 0.28 * smooth;
        let last_idx = anim.frames.len().saturating_sub(1);
        let f_idx = u * last_idx as f32;
        let i0 = (f_idx.floor() as usize).min(last_idx);
        let i1 = (i0 + 1).min(last_idx);
        let blend = (f_idx - i0 as f32).clamp(0.0, 1.0);
        let frame0 = &anim.frames[i0];
        let frame1 = &anim.frames[i1];
        for snap0 in &frame0.fighters {
            if !anim.affected_seats.contains(&snap0.seat) {
                continue;
            }
            if let Some(p) = self.players.iter_mut().find(|p| p.seat == snap0.seat) {
                let snap1 = frame1.fighters.iter()
                    .find(|f| f.seat == snap0.seat)
                    .unwrap_or(snap0);
                let stats = p.stats();
                p.runner.x = snap0.x + (snap1.x - snap0.x) * blend;
                p.runner.z = snap0.z + (snap1.z - snap0.z) * blend;
                p.runner.vx = 0.0;
                p.runner.vz = 0.0;
                // Shortest-angle facing interpolation so champions turn back smoothly.
                let raw_df = snap1.facing - snap0.facing;
                let df = if raw_df.is_finite() {
                    (raw_df + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                        - std::f32::consts::PI
                } else {
                    0.0
                };
                p.facing = snap0.facing + df * blend;
                let inv_blend = 1.0 - blend;
                let rewound_hp = (snap0.hp * inv_blend + snap1.hp * blend).clamp(1.0, stats.health);
                let rewound_mana = (snap0.mana * inv_blend + snap1.mana * blend).clamp(0.0, stats.mana);
                p.hp = rewound_hp;
                p.mana = rewound_mana;
            }
        }
        if self.time < DRAFT {
            for t in 0..2 {
                let (x0, z0, hp0) = frame0.spar[t];
                let (x1, z1, hp1) = frame1.spar[t];
                self.spar[t].x = x0 + (x1 - x0) * blend;
                self.spar[t].z = z0 + (z1 - z0) * blend;
                self.spar[t].hp = (hp0 + (hp1 - hp0) * blend).clamp(1.0, SPAR_HP);
            }
        }
        if anim.left > 0.0 {
            self.rewind_anim = Some(anim);
            return true;
        }
        // Finalize rewind from the exact oldest frame: restore positions, HP, mana,
        // alive/respawn state, score, and any kill-bounty credit earned during the
        // rewound window (so killing a champion twice yields no double bounty), while
        // keeping shopped items and cooldowns intact.
        let target = &anim.frames[last_idx];
        self.duel_realms.clear();
        self.blackouts.clear();
        self.time_slows.clear();
        self.fate_tethers.clear();
        if self.time < DRAFT {
            for t in 0..2 {
                let (tx, tz, thp) = target.spar[t];
                self.spar[t].x = tx;
                self.spar[t].z = tz;
                self.spar[t].hp = thp.clamp(1.0, SPAR_HP);
                self.spar[t].knock_left = 0.0;
                self.spar[t].stun = 0.0;
            }
        }
        for snap in &target.fighters {
            if !anim.affected_seats.contains(&snap.seat) {
                continue;
            }
            if let Some(p) = self.players.iter_mut().find(|p| p.seat == snap.seat) {
                let stats = p.stats();
                p.runner.x = snap.x;
                p.runner.z = snap.z;
                p.runner.vx = 0.0;
                p.runner.vz = 0.0;
                p.facing = snap.facing;
                // Keep living rewound champions alive (at least 10% HP if they were barely clinging to life)
                p.hp = snap.hp.clamp((stats.health * 0.10).max(1.0), stats.health);
                p.mana = snap.mana.clamp(0.0, stats.mana);
                p.effects = snap.effects.clone();
                p.kit.travel = None;
                p.kit.casting = None;
                p.kit.drag_victim = None;
                p.kit.drag_spar = None;
                p.kit.swallow_victim = None;
                p.kit.swallow_spar = None;
                p.kit.swallowed_by = None;
                p.kit.crane_claw = None;
                p.kit.crane_hoisted_by = None;
                p.kit.snowball = None;
                p.kit.puppet_by = None;
                p.kit.death_debt_left = 0.0;
                p.kit.death_debt_stored = 0.0;
                p.kit.magnetic_anchor = None;
                p.kit.echo_replay_left = 0.0;
                p.kit.echo_ghost_pos = None;
                p.kit.siphon_left = 0.0;
                p.kit.mirror_spin_left = 0.0;
                p.kit.puff_mg_left = 0.0;
                p.kit.boiler_fuse_left = 0.0;
                p.kit.boiler_fuse_raw = 0.0;
                p.kit.abyssal_grab_left = 0.0;
                p.kit.abyssal_grab_victims.clear();
                p.kit.abyssal_grab_spar = false;
                p.kit.puff_overheat_left = 0.0;
                p.kit.puff_e_spin_left = 0.0;
                p.kit.shadow_e_recast = 0.0;
                p.kit.shadow_w_cd = 0.0;
                p.kit.shadow_w_swapped = false;
                p.orders.clear();
                p.auto_windup = 0.0;
                p.auto_windup_target = None;
            }
        }
        self.rewind_history.clear();
        events.push(json!({"kind": "crownfall_rewind_done", "seat": anim.caster_seat}));
        false
    }
}
