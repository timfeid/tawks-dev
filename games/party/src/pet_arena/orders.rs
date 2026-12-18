//! Standing orders, casts and commands from a seat, and the per-tick input an order becomes.
use std::collections::VecDeque;

use super::*;
use crate::bout::{ArenaAction, ArenaCast, ArenaCommand, ArenaOrder};

const ARRIVE: f32 = 0.02;
/// An attack move turns on enemies this far beyond basic attack range.
pub const ATTACK_MOVE_ACQUIRE: f32 = 2.5;
const ATTACK_MOVE_LEASH: f32 = 1.0;
/// A pet has to be this much nearer than a champion to be taken first.
pub const ATTACK_MOVE_TIE: f32 = 0.5;
/// An attack order outlives its target being out of sight for this long.
pub const ORDER_FOG_PATIENCE: f32 = 2.0;
/// A walker stops this far inside attack range, so a target drifting at the
/// edge does not make it step back and forth.
const APPROACH: f32 = 0.9;
const STUCK_SECONDS: f32 = 0.6;
const MAX_QUEUED_COMMANDS: usize = 16;
/// Server-side input buffer window for human ability and Rift Spell presses:
/// a press arriving during brief CC, cast lock, or the final 180 ms of a
/// cooldown automatically fires on the first legal tick.
pub const INPUT_BUFFER_SECONDS: f32 = 0.18;

#[derive(Clone, Copy, Debug)]
pub(super) enum BufferedInput {
    Cast(ArenaCast),
    Spell { slot: u8, yaw: f32, reach: f32 },
}

#[derive(Clone, Debug, Default)]
pub(super) struct Orders {
    /// The last order and cast sequence numbers taken up.
    pub(super) seq: u32,
    pub(super) cast_seq: u32,
    pub(super) current: Option<ArenaOrder>,
    /// The newest order and cast not yet taken up: they wait out a stun or
    /// a cast lock.
    queued: Option<(u32, ArenaOrder)>,
    queued_cast: Option<(u32, ArenaCast)>,
    /// Short-lived ability or Rift Spell input buffer (`INPUT_BUFFER_SECONDS`)
    /// so presses near the end of silence, root, cast lock, or cooldown fire on
    /// the very first legal tick instead of silently dropping.
    buffered: Option<(BufferedInput, f32)>,
    commands: VecDeque<ArenaCommand>,
    /// The command and cast carried out this tick.
    pub(super) command: Option<ArenaCommand>,
    pub(super) cast: Option<ArenaCast>,
    /// What an attack move has turned on.
    pub(super) engaged: Option<ArenaTarget>,
    in_range: bool,
    last_seen: Option<(f32, f32)>,
    lost: f32,
    walked_from: Option<(f32, f32)>,
    stuck: f32,
}
impl Orders {
    fn drop_order(&mut self) {
        self.current = None;
        self.engaged = None;
        self.in_range = false;
        self.last_seen = None;
        self.lost = 0.0;
        self.walked_from = None;
        self.stuck = 0.0;
    }
    /// Forget everything asked for, keeping the sequence numbers already
    /// reported.
    pub(super) fn clear(&mut self) {
        if let Some((seq, _)) = self.queued.take() { self.seq = seq; }
        if let Some((seq, _)) = self.queued_cast.take() { self.cast_seq = seq; }
        self.buffered = None;
        self.commands.clear();
        self.command = None;
        self.cast = None;
        self.drop_order();
    }
    pub(super) fn buffer_cast(&mut self, cast: ArenaCast) {
        self.buffered = Some((BufferedInput::Cast(cast), INPUT_BUFFER_SECONDS));
    }
    pub(super) fn buffer_spell(&mut self, slot: u8, yaw: f32, reach: f32) {
        self.buffered = Some((BufferedInput::Spell { slot, yaw, reach }, INPUT_BUFFER_SECONDS));
    }
    pub(super) fn clear_buffer(&mut self) {
        self.buffered = None;
    }
    pub(super) fn take_buffered(&mut self) -> Option<(BufferedInput, f32)> {
        self.buffered.take()
    }
    pub(super) fn put_buffered(&mut self, input: BufferedInput, left: f32) {
        if left > 0.0 {
            self.buffered = Some((input, left));
        }
    }
    /// What `clear` forgets, except that a knocked-out champion's shop
    /// commands still stand: it buys, sells and takes back while it waits.
    fn clear_but_shop(&mut self) {
        let shop = |command: &ArenaCommand| matches!(command, ArenaCommand::Buy { .. }
            | ArenaCommand::Sell { .. } | ArenaCommand::Undo | ArenaCommand::SwapSlots { .. }
            | ArenaCommand::RankUp { .. } | ArenaCommand::PickAugment { .. });
        let (waiting, now) = (std::mem::take(&mut self.commands), self.command.take());
        self.clear();
        self.commands = waiting.into_iter().filter(|command| shop(command)).collect();
        self.command = now.filter(|command| shop(command));
    }
    pub(super) fn pressed(&self, command: ArenaCommand) -> bool {
        self.command == Some(command)
    }
}

enum Sight {
    Gone,
    Hidden,
    At(f32, f32),
}

fn finite_order(order: ArenaOrder) -> bool {
    match order {
        ArenaOrder::Move { x, z } | ArenaOrder::AttackMove { x, z } => x.is_finite() && z.is_finite(),
        ArenaOrder::Attack { .. } | ArenaOrder::Stop | ArenaOrder::Hold => true,
    }
}
fn finite_command(command: ArenaCommand) -> bool {
    match command {
        ArenaCommand::UseSlot { yaw, reach, .. }
        | ArenaCommand::CastSpell { yaw, reach, .. } => yaw.is_finite() && reach.is_finite(),
        ArenaCommand::UseFieldGadget { x, z } => x.is_finite() && z.is_finite(),
        _ => true,
    }
}
fn zero() -> Stick {
    Stick { x: 0.0, z: 0.0 }
}
/// The stick that walks from `from` toward `target` round walls and
/// structures, and whether this step lands on it. The last step is shortened
/// so the walker stops on the point.
fn walk_stick(paths: &CrownfallPaths, from: (f32, f32), target: (f32, f32), step: f32) -> (Stick, bool) {
    let route = paths.route(from, target);
    let goal = route.goal();
    let left = (goal.0 - from.0).hypot(goal.1 - from.1);
    if left <= ARRIVE || step <= 0.0 { return (zero(), left <= ARRIVE); }
    let waypoint = route.next();
    let (dx, dz) = (waypoint.0 - from.0, waypoint.1 - from.1);
    let length = dx.hypot(dz).max(0.001);
    if route.is_direct() && length <= step {
        (Stick { x: dx / step, z: dz / step }, true)
    } else {
        (Stick { x: dx / length, z: dz / length }, false)
    }
}

impl PetArena {
    pub(super) fn take_action(&mut self, seat: u8, action: ArenaAction) {
        if self.kind != 1 || self.result.is_some() { return; }
        let Some(p) = self.players.iter_mut().find(|p| p.seat == seat && !p.is_bot) else { return };
        match action {
            ArenaAction::Order { seq, order } => {
                if self.trial_resume.is_none() && finite_order(order) {
                    p.orders.queued = Some((seq, order));
                }
            }
            ArenaAction::Cast { seq, cast } => {
                if self.trial_resume.is_none()
                    && cast.slot <= SUMMON_CMD_SLOT
                    && cast.x.is_finite()
                    && cast.z.is_finite()
                    && cast.to_x.is_none_or(f32::is_finite)
                    && cast.to_z.is_none_or(f32::is_finite)
                {
                    p.orders.queued_cast = Some((seq, cast));
                    p.orders.clear_buffer();
                }
            }
            ArenaAction::Command(command) => {
                if finite_command(command) && p.orders.commands.len() < MAX_QUEUED_COMMANDS {
                    p.orders.commands.push_back(command);
                }
            }
        }
    }
    /// One command a seat a tick, so two sent together both land.
    pub(super) fn next_commands(&mut self) {
        for p in self.players.iter_mut().filter(|p| !p.is_bot) {
            p.orders.command = p.orders.commands.pop_front();
        }
    }
    pub(super) fn interacting(&self, seat: u8, inputs: &[(u8, Input)]) -> bool {
        inputs.iter().any(|(other, input)| *other == seat && input.pitch >= 1.35)
            || self.players.iter().any(|p| p.seat == seat
                && p.orders.pressed(ArenaCommand::Interact))
    }
    /// Where a point order may end: outside walls and inside the map.
    fn order_point(&self, index: usize, x: f32, z: f32) -> (f32, f32) {
        let (mut x, mut z) = (x, z);
        let layout = self.layout();
        if self.time < DRAFT {
            if self.map.is_yule_valley() {
                let home = layout.rift_pos;
                x = x.clamp(home.0 - 11.0, home.0 + 11.0);
                z = z.clamp(home.1 - 11.0, home.1 + 11.0);
            } else if self.map == MapKind::CrownTrain {
                let home = if self.players[index].team == 0 { -62.0 } else { 62.0 };
                x = x.clamp(home - 11.0, home + 11.0);
                z = z.clamp(-12.0, 12.0);
            } else if self.short {
                let home = if self.players[index].team == 0 { -54.0 } else { 54.0 };
                x = x.clamp(home - 11.0, home + 11.0);
                z = z.clamp(-10.0, 10.0);
            } else {
                let home = if self.players[index].team == 0 { -36.0 } else { 36.0 };
                x = x.clamp(home - 9.0, home + 9.0);
                z = z.clamp(-9.0, 9.0);
            }
        }
        if self.map == MapKind::Summit {
            let clamped = summit_clamp_bounds_inset(x, z, 0.5);
            x = clamped.0;
            z = clamped.1;
        } else if self.map == MapKind::Yuletide {
            let clamped = yule_clamp_hex_bounds_inset(x, z, 0.5);
            x = clamped.0;
            z = clamped.1;
        } else if self.map == MapKind::CrownTrain {
            x = x.clamp(-(TRAIN_HALF_X - 0.5), TRAIN_HALF_X - 0.5);
            z = z.clamp(-(TRAIN_HALF_Z - 0.5), TRAIN_HALF_Z - 0.5);
        } else if self.short {
            let (hx, hz) = (self.short_half_length(), self.short_half_width());
            x = x.clamp(-(hx - 0.5), hx - 0.5);
            z = z.clamp(-hz, hz);
        } else {
            let radius = x.hypot(z);
            let edge = ARENA_RADIUS - 0.5;
            if radius > edge {
                x *= edge / radius;
                z *= edge / radius;
            }
        }
        self.paths.walkable((x, z), (x, z))
    }
    fn order_target(&self, index: usize, target: ArenaTarget) -> Sight {
        let team = self.players[index].team;
        if self.time < DRAFT {
            let spar = &self.spar[team as usize];
            return if target == ArenaTarget::Spar { Sight::At(spar.x, spar.z) } else { Sight::Gone };
        }
        match target {
            ArenaTarget::Spar => Sight::Gone,
            ArenaTarget::Beacon { id } => {
                match self.beacons.iter().find(|b| b.id == id && b.team != team) {
                    Some(b) if self.point_visible_to_team(team, b.x, b.z) => Sight::At(b.x, b.z),
                    Some(_) => Sight::Hidden,
                    None => Sight::Gone,
                }
            }
            ArenaTarget::Turret { id } => {
                match self.zones.iter().find(|z| z.id == id && z.is_targetable_zone()
                    && self.players[z.owner].team != team) {
                    Some(z) if self.point_visible_to_team(team, z.x, z.z) => Sight::At(z.x, z.z),
                    Some(_) => Sight::Hidden,
                    None => Sight::Gone,
                }
            }
            ArenaTarget::Champion { seat } => {
                let Some((other, enemy)) = self.players.iter().enumerate()
                    .find(|(other, enemy)| *other != index && enemy.seat == seat
                        && enemy.team != team && enemy.selected) else { return Sight::Gone };
                if enemy.respawn > 0.0 || enemy.stocks == 0 || enemy.busy { Sight::Gone }
                else if self.hidden_from(index, other) { Sight::Hidden }
                else { Sight::At(enemy.runner.x, enemy.runner.z) }
            }
            ArenaTarget::Minion { id } => {
                let Some(minion) = self.minions.iter()
                    .find(|m| m.id == id && m.team != team && m.hp > 0.0)
                    else { return Sight::Gone };
                if self.point_visible_to_team(team, minion.x, minion.z) {
                    Sight::At(minion.x, minion.z)
                } else { Sight::Hidden }
            }
            ArenaTarget::Tower { index: tower } => {
                match self.towers.get(tower as usize) {
                    Some(t) if t.team != team && t.hp > 0.0
                        && self.tower_open(tower as usize) => Sight::At(t.x, t.z),
                    _ => Sight::Gone,
                }
            }
            ArenaTarget::Crown => {
                if self.crown_open(team as usize) {
                    let (x, z) = self.layout().crowns[1 - team as usize];
                    Sight::At(x, z)
                } else { Sight::Gone }
            }
        }
    }
    /// What an attack move turns on: the nearest enemy champion or pet in
    /// reach and in sight, a champion winning when a pet is no nearer than
    /// `ATTACK_MOVE_TIE`; with neither, the nearest tower or the Crown.
    pub(super) fn acquire(&self, index: usize) -> Option<ArenaTarget> {
        let p = &self.players[index];
        let (x, z, team) = (p.runner.x, p.runner.z, p.team);
        let reach = self.attack_range(index) + ATTACK_MOVE_ACQUIRE;
        let layout = self.layout();
        let near = |tx: f32, tz: f32| {
            let distance = (tx - x).hypot(tz - z);
            (distance <= reach && layout.sight_clear((x, z), (tx, tz))).then_some(distance)
        };
        if self.time < DRAFT {
            let spar = &self.spar[team as usize];
            return near(spar.x, spar.z).map(|_| ArenaTarget::Spar);
        }
        let champion = self.players.iter().enumerate()
            .filter(|(other, enemy)| *other != index && enemy.team != team && enemy.selected
                && enemy.respawn <= 0.0 && enemy.stocks > 0 && !enemy.busy
                && !enemy.effects.untouchable()
                && self.same_duel_realm(*other, Some(index)))
            .filter_map(|(other, enemy)| {
                let d = near(enemy.runner.x, enemy.runner.z)?;
                (!self.hidden_from(index, other))
                    .then_some((ArenaTarget::Champion { seat: enemy.seat }, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let minion = self.minions.iter()
            .filter(|m| m.team != team && m.hp > 0.0)
            .filter_map(|m| {
                let d = near(m.x, m.z)?;
                self.point_visible_to_team(team, m.x, m.z)
                    .then_some((ArenaTarget::Minion { id: m.id }, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match (champion, minion) {
            (Some((target, distance)), Some((_, pet))) if distance <= pet + ATTACK_MOVE_TIE =>
                return Some(target),
            (Some((target, _)), None) | (None, Some((target, _))) | (Some(_), Some((target, _))) =>
                return Some(target),
            (None, None) => {}
        }
        let crown = layout.crowns[1 - team as usize];
        self.zones.iter()
            .filter(|z| z.is_targetable_zone() && self.players[z.owner].team != team)
            .filter_map(|z| {
                let d = near(z.x, z.z)?;
                self.point_visible_to_team(team, z.x, z.z)
                    .then_some((ArenaTarget::Turret { id: z.id }, d))
            })
            .chain(self.towers.iter().enumerate()
                .filter(|(tower, t)| t.team != team && t.hp > 0.0 && self.tower_open(*tower))
                .filter_map(|(tower, t)| near(t.x, t.z)
                    .map(|distance| (ArenaTarget::Tower { index: tower as u8 }, distance))))
            .chain(near(crown.0, crown.1).filter(|_| self.crown_open(team as usize))
                .map(|distance| (ArenaTarget::Crown, distance)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(target, _)| target)
    }
    /// Walk until the target is in basic attack range and in sight, then
    /// stand so the basic attack takes it.
    fn pursue(&mut self, index: usize, at: (f32, f32), step: f32) -> Stick {
        let p = &self.players[index];
        let from = (p.runner.x, p.runner.z);
        let range = self.attack_range(index);
        let distance = (at.0 - from.0).hypot(at.1 - from.1);
        let clear = self.layout().sight_clear(from, at);
        let reached = clear && distance < range * if p.orders.in_range { 1.0 } else { APPROACH };
        // A swing already begun still lands on a target a step out of range.
        let swinging = clear && p.auto_windup > 0.0 && distance < range + AUTO_RELEASE_LEASH;
        // A swing that has released is finished where it was thrown.
        let finishing = p.auto_backswing > 0.0;
        self.players[index].orders.in_range = reached;
        if reached || swinging || finishing { zero() }
        else { walk_stick(&self.paths, from, at, step).0 }
    }
    /// The input a person's standing order amounts to this tick. A stick the
    /// person is pushing wins and ends the order.
    pub(super) fn order_input(&mut self, index: usize, mut input: Input, dt: f32, gated: bool) -> Input {
        self.players[index].orders.cast = None;
        let p = &self.players[index];
        if p.respawn > 0.0 || p.stocks == 0 {
            self.players[index].orders.clear_but_shop();
            return input;
        }
        let held = p.effects.held() > 0.0;
        if input.stick.x.hypot(input.stick.z) > 0.1 {
            let orders = &mut self.players[index].orders;
            if let Some((seq, _)) = orders.queued.take() { orders.seq = seq; }
            orders.drop_order();
        } else if !held {
            if let Some((seq, order)) = self.players[index].orders.queued.take() {
                let order = match order {
                    ArenaOrder::Move { x, z } => {
                        let (x, z) = self.order_point(index, x, z);
                        Some(ArenaOrder::Move { x, z })
                    }
                    ArenaOrder::AttackMove { x, z } => {
                        let (x, z) = self.order_point(index, x, z);
                        Some(ArenaOrder::AttackMove { x, z })
                    }
                    ArenaOrder::Stop => Some(ArenaOrder::Stop),
                    other => Some(other),
                };
                if !self.order_keeps_swing(index, order) { self.cancel_attack(index); }
                let p = &mut self.players[index];
                p.orders.drop_order();
                p.orders.current = order;
                p.orders.seq = seq;
                p.recall = 0.0;
            }
        }
        if !held {
            let p = &self.players[index];
            let busy_casting = p.kit.casting.is_some();
            let busy_travel = p.kit.travel.is_some();
            let can_pop_cast = self.players[index].orders.queued_cast.is_some_and(|(_, cast)| {
                let summon_cmd = cast.slot == SUMMON_CMD_SLOT;
                let w_combo = (p.champ == TUSKRAM && cast.slot == 1)
                    && p.kit.travel.is_some_and(|t| t.slot == 2);
                summon_cmd || (!busy_casting && (!busy_travel || w_combo))
            });
            if can_pop_cast {
                if let Some((seq, cast)) = self.players[index].orders.queued_cast.take() {
                    let orders = &mut self.players[index].orders;
                    orders.cast_seq = seq;
                    if !gated { orders.cast = Some(cast); }
                }
            }
        }
        if gated {
            self.players[index].orders.clear_buffer();
        }
        let home = self.layout().crowns[self.players[index].team as usize];
        let p = &mut self.players[index];
        // A recall that is about to start ends the standing order, as a
        // champion cannot channel while walking.
        if !self.map.is_short()
            && p.orders.pressed(ArenaCommand::Recall)
            && p.recall <= 0.0
            && !gated
            && !held
            && self.time >= DRAFT
            && (p.runner.x - home.0).hypot(p.runner.z - home.1) >= 8.0 {
            p.orders.drop_order();
        }
        let Some(order) = p.orders.current else { return input };
        input.stick = zero();
        input.arena_target = match order {
            ArenaOrder::Attack { target } => Some(target),
            ArenaOrder::AttackMove { .. } => p.orders.engaged,
            _ => None,
        };
        // A rooted, dashing, perched, or long-casting champion keeps its order and walks on when free.
        let planted = p.kit.travel.is_some()
            || p.kit.roost > 0.0
            || p.kit.casting.is_some_and(|c| c.total >= CAST_HOLDS_FROM);
        if gated || held || p.effects.cannot_move() || planted { return input; }
        let from = (p.runner.x, p.runner.z);
        let step = p.speed() * dt;
        if let Some(before) = p.orders.walked_from.take() {
            let moved = (from.0 - before.0).hypot(from.1 - before.1);
            p.orders.stuck = if moved < step * 0.25 { p.orders.stuck + dt } else { 0.0 };
            if p.orders.stuck > STUCK_SECONDS {
                p.orders.drop_order();
                input.arena_target = None;
                return input;
            }
        }
        let stick = match order {
            ArenaOrder::Move { x, z } => {
                let (stick, arrived) = walk_stick(&self.paths, from, (x, z), step);
                let team = self.players[index].team;
                let grabbing_lantern = self.zones.iter().any(|zone| {
                    zone.kind == ZoneKind::Moonbeam
                        && zone.left > 0.0
                        && zone.owner != index
                        && self.players[zone.owner].team == team
                        && (zone.x - x).hypot(zone.z - z) <= 2.4
                });
                if arrived && !grabbing_lantern { self.players[index].orders.drop_order(); }
                stick
            }
            ArenaOrder::Attack { target } => match self.order_target(index, target) {
                Sight::Gone => {
                    self.players[index].orders.drop_order();
                    input.arena_target = None;
                    zero()
                }
                Sight::Hidden => {
                    let orders = &mut self.players[index].orders;
                    orders.lost += dt;
                    orders.in_range = false;
                    if orders.lost > ORDER_FOG_PATIENCE {
                        orders.drop_order();
                        input.arena_target = None;
                        zero()
                    } else {
                        orders.last_seen.map_or(zero(), |seen|
                            walk_stick(&self.paths, from, seen, step).0)
                    }
                }
                Sight::At(x, z) => {
                    let orders = &mut self.players[index].orders;
                    orders.lost = 0.0;
                    orders.last_seen = Some((x, z));
                    self.pursue(index, (x, z), step)
                }
            },
            ArenaOrder::AttackMove { x, z } => {
                let leash = self.attack_range(index) + ATTACK_MOVE_ACQUIRE + ATTACK_MOVE_LEASH;
                let p = &self.players[index];
                let kept = p.orders.engaged.and_then(|target| match self.order_target(index, target) {
                    Sight::At(tx, tz) if (tx - from.0).hypot(tz - from.1) <= leash => Some((target, (tx, tz))),
                    _ => None,
                });
                let found = kept.or_else(|| self.acquire(index).and_then(|target|
                    match self.order_target(index, target) {
                        Sight::At(tx, tz) => Some((target, (tx, tz))),
                        _ => None,
                    }));
                let was = self.players[index].orders.engaged;
                self.players[index].orders.engaged = found.map(|(target, _)| target);
                if was != self.players[index].orders.engaged {
                    self.players[index].orders.in_range = false;
                }
                input.arena_target = self.players[index].orders.engaged;
                match found {
                    Some((_, at)) => self.pursue(index, at, step),
                    None => {
                        let (stick, arrived) = walk_stick(&self.paths, from, (x, z), step);
                        if arrived { self.players[index].orders.drop_order(); }
                        stick
                    }
                }
            }
            ArenaOrder::Hold | ArenaOrder::Stop => zero(),
        };
        if stick.x != 0.0 || stick.z != 0.0 {
            let orders = &mut self.players[index].orders;
            if orders.current.is_some() { orders.walked_from = Some(from); }
        } else {
            self.players[index].orders.stuck = 0.0;
        }
        input.stick = stick;
        input
    }
    /// The aim and reach of a cast, taken from where the caster stands now.
    pub(super) fn cast_aim(&self, index: usize, cast: ArenaCast) -> (f32, f32) {
        let p = &self.players[index];
        let (x, z) = cast.target.and_then(|target| self.cast_target(index, target))
            .unwrap_or((cast.x, cast.z));
        let (dx, dz) = (x - p.runner.x, z - p.runner.z);
        let reach = dx.hypot(dz);
        let yaw = if reach > 0.01 { dx.atan2(dz) } else { p.action_yaw };
        (yaw, reach.clamp(0.0, 100.0))
    }
    /// A cast may be aimed at an ally as well as at an enemy in sight.
    fn cast_target(&self, index: usize, target: ArenaTarget) -> Option<(f32, f32)> {
        if let ArenaTarget::Champion { seat } = target {
            let ally = self.players.iter().find(|other| other.seat == seat
                && other.team == self.players[index].team && other.selected
                && other.respawn <= 0.0 && !other.busy);
            if let Some(ally) = ally { return Some((ally.runner.x, ally.runner.z)); }
        }
        match self.order_target(index, target) {
            Sight::At(x, z) => Some((x, z)),
            _ => None,
        }
    }
    pub(super) fn order_view(&self, index: usize) -> Value {
        let orders = &self.players[index].orders;
        let mut view = orders.current.map_or(Value::Null, |order| json!(order));
        if matches!(orders.current, Some(ArenaOrder::AttackMove { .. })) {
            view["target"] = json!(orders.engaged);
        }
        view
    }
}
