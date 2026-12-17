// Runs one round of a game: setup, a fixed 60 Hz tick, bots for bot seats and
// the view. made-simd drives it inside its QuickJS sandbox, and node tests
// drive it directly. It is kit code, not game code.

import { createView, seeded, BUTTONS, DIRECTIONS, MAX_PITCH, MAX_CHOICES } from './core.js';

export const TICK_HZ = 60;
export const FRAME_HZ = 20;
export const DT = 1 / TICK_HZ;
const MAX_EVENTS_PER_FRAME = 64;

const IDLE = Object.freeze({ move: { x: 0, z: 0 }, aim: null, held: {}, presses: {}, look: null, pick: null });

function cleanStick(m) {
  if (!m || typeof m !== 'object') return { x: 0, z: 0 };
  let x = Number.isFinite(m.x) ? m.x : 0;
  let z = Number.isFinite(m.z) ? m.z : 0;
  const l = Math.hypot(x, z);
  if (l > 1) { x /= l; z /= l; }
  return { x, z };
}

function cleanAim(a) {
  if (!a || typeof a !== 'object' || !Number.isFinite(a.x) || !Number.isFinite(a.z)) return null;
  return { x: a.x, z: a.z };
}

function cleanLook(l) {
  if (!l || typeof l !== 'object' || !Number.isFinite(l.yaw)) return null;
  const pitch = Number.isFinite(l.pitch) ? Math.min(MAX_PITCH, Math.max(-MAX_PITCH, l.pitch)) : 0;
  return { yaw: Math.atan2(Math.sin(l.yaw), Math.cos(l.yaw)), pitch };
}

const cleanPick = (p) => (Number.isInteger(p) && p >= 0 && p < MAX_CHOICES ? p : null);

/** A stick direction counts as held past this much. */
const TAP_AT = 0.5;
const stickHeld = (move, d) =>
  d === 'up' ? move.z < -TAP_AT : d === 'down' ? move.z > TAP_AT : d === 'left' ? move.x < -TAP_AT : move.x > TAP_AT;

/**
 * `seats` is [{seat, name, bot, skill, body: {radius, mass, speed}}], skill
 * from 0 to 1. Human input arrives through `input(seat, raw)` as the
 * protocol's Input: {move: {x, z}, aim: {x, z} | null, look: {yaw, pitch} |
 * null, pick, held: {action, alt, jump, crouch}, presses: {...}} where
 * presses count every press (and direction tap, and pick) so far, so a tap
 * shorter than a tick still registers.
 */
export function createRunner(game, { seats, seed = 1 }) {
  const rand = seeded(seed);
  const seatList = seats.map((s) => ({
    seat: s.seat, name: s.name, bot: !!s.bot, skill: s.skill === undefined ? 0.4 : s.skill,
    body: { radius: 1, mass: 1, speed: 1, ...(s.body || {}) },
  }));
  const bySeat = new Map(seatList.map((s) => [s.seat, s]));
  const raw = new Map();
  const last = new Map();
  const botOut = new Map();
  const botPrev = new Map();
  const botActed = {};
  let events = [];
  let time = 0;
  let tick = 0;
  let frameN = 0;
  let placements = null;

  const skill = (seat) => (bySeat.get(seat) ? bySeat.get(seat).skill : 0.4);
  const rosterView = seatList.map((s) => ({ seat: s.seat, name: s.name, bot: s.bot }));

  const inputFor = (seat) => {
    const s = bySeat.get(seat);
    if (!s) return frameInput(IDLE, IDLE, false);
    if (s.bot) {
      const out = botOut.get(seat) || {};
      const move = cleanStick(out.move);
      const prevMove = cleanStick((botPrev.get(seat) || {}).move);
      const pick = cleanPick(out.pick);
      return {
        move,
        aim: cleanAim(out.aim),
        look: cleanLook(out.look),
        held: (a) => (DIRECTIONS.includes(a) ? stickHeld(move, a) : !!out[a]),
        pressed: (a) => (DIRECTIONS.includes(a) ? stickHeld(move, a) && !stickHeld(prevMove, a) : !!out[a]),
        picked: () => pick,
      };
    }
    return frameInput(raw.get(seat) || IDLE, last.get(seat) || IDLE, true);
  };

  function frameInput(now, before, human) {
    const move = cleanStick(now.move);
    const prevMove = cleanStick(before.move);
    const count = (input, a) => (input.presses && input.presses[a]) || 0;
    return {
      move,
      aim: cleanAim(now.aim),
      look: cleanLook(now.look),
      held: (a) => (DIRECTIONS.includes(a) ? stickHeld(move, a) : !!(now.held && now.held[a])),
      pressed: (a) => {
        if (!human) return false;
        if (count(now, a) > count(before, a)) return true;
        return DIRECTIONS.includes(a) ? stickHeld(move, a) && !stickHeld(prevMove, a) : !!(now.held && now.held[a]) && !(before.held && before.held[a]);
      },
      picked: () => (human && count(now, 'pick') > count(before, 'pick') ? cleanPick(now.pick) : null),
    };
  }

  const setupCtx = { seats: rosterView.map((r) => ({ ...r, skill: skill(r.seat), body: { ...bySeat.get(r.seat).body } })), rand };
  let state = game.setup(setupCtx);
  if (state === undefined || state === null || typeof state !== 'object') throw new Error('setup: return the state object');

  const tickCtx = {
    dt: DT,
    get time() { return time; },
    get tick() { return tick; },
    seats: setupCtx.seats,
    rand,
    skill,
    input: inputFor,
    emit(event) {
      if (events.length < MAX_EVENTS_PER_FRAME * 4) events.push(event);
    },
    end(p) {
      if (placements === null) placements = p;
    },
  };

  const botCtx = {
    dt: DT,
    get time() { return time; },
    seats: setupCtx.seats,
    rand,
    skill,
  };

  return {
    meta: game.meta,

    input(seat, value) {
      const s = bySeat.get(seat);
      if (!s || s.bot) return;
      raw.set(seat, value && typeof value === 'object' ? value : IDLE);
    },

    /** Advances one tick. Returns the placements once the game has ended, else null. */
    step() {
      if (placements !== null) return placements;
      for (const s of seatList) {
        if (!s.bot) continue;
        const out = game.bot(state, s.seat, botCtx) || {};
        botPrev.set(s.seat, botOut.get(s.seat) || {});
        botOut.set(s.seat, out);
        const acted = out.action || out.alt || out.jump || out.crouch || cleanPick(out.pick) !== null;
        if (acted && botActed[s.seat] === undefined) botActed[s.seat] = time;
      }
      game.tick(state, tickCtx);
      for (const s of seatList) if (!s.bot) last.set(s.seat, raw.get(s.seat) || IDLE);
      tick += 1;
      time = tick * DT;
      return placements;
    },

    /** The scene now, with the one-off effects of every event since the last frame. */
    frame() {
      const v = createView({ n: frameN++, t: time, seats: rosterView });
      game.view(state, v);
      if (game.effect) for (const e of events.slice(0, MAX_EVENTS_PER_FRAME)) game.effect(e, v);
      events = [];
      return v.build();
    },

    get time() { return time; },
    /** When each bot seat first pressed action or alt, in seconds, for the gates. */
    stats: () => ({ acted: botActed }),
    get placements() { return placements; },
    state: () => state,
    restore(json) {
      state = JSON.parse(json);
    },
    buttons: BUTTONS,
  };
}
