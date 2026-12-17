import { defineGame, ring, body, dist, norm, shuffle, rankOuts } from '@tawks/made-kit';

const TAU = Math.PI * 2;
const CORE_RADIUS = 2.8;
// The rings round the core, innermost first: outer edge, sections, and when they crack.
const RINGS = [
  { outer: 5.2, count: 6, from: 50, until: 62 },
  { outer: 7.6, count: 9, from: 31, until: 47 },
  { outer: 10, count: 12, from: 10, until: 28 },
];
const CRACK_S = 2.2;
const FALL_S = 0.6;
const CORE_SHRINK = [66, 78];
const CORE_MIN = 0.7;
const SECONDS = 80;
const RUN = 8.5;

const WINDUP_S = 0.22;
const SHOVE_COOLDOWN = 0.85;
const SHOVE_REACH = 2.4;
const SHOVE_CONE = 0.5;
const SHOVE_SPEED = 9.5;
const SHOVE_STAGGER = 0.45;
const BRACE_SETTLE = 0.3;
const BRACED_TAKES = 0.3;
const RECOIL_SPEED = 7;
const RECOIL_STAGGER = 0.35;
const WINDUP_PACE = 0.35;
const LUNGE_SPEED = 4;
const SLIDE_DRAG = 2;
const GRAVITY = 22;
const OUT_DEPTH = -9;
const STILL_STICK = 0.15;
const CREDIT_S = 2.5;
const BODY_GAP = 1.1;

const SOLID = 0;
const CRACKING = 1;
const FALLING = 2;
const GONE = 3;

// Party footing: a quick start, and friction that stops you within a few tenths of a second.
function run(p, move, dt, speed) {
  const push = Math.min(1, Math.hypot(move.x, move.z));
  if (push > 1e-3) {
    const l = Math.hypot(move.x, move.z);
    const wx = move.x / l;
    const wz = move.z / l;
    const add = Math.max(0, speed * push - (p.vx * wx + p.vz * wz));
    const step = Math.min(55 * dt, add);
    p.vx += wx * step;
    p.vz += wz * step;
  }
  const moving = Math.hypot(p.vx, p.vz);
  if (moving > 0) {
    const drop = moving * 9 * dt * Math.min(1.2, Math.max(0.7, 2 - p.mass)) * (push > 0.1 ? 0.35 : 1);
    const keep = Math.max(0, moving - drop) / moving;
    p.vx *= keep;
    p.vz *= keep;
  }
  p.x += p.vx * dt;
  p.z += p.vz * dt;
}

const toward = (from, to) => norm({ x: to.x - from.x, z: to.z - from.z });
const ahead = (p) => ({ x: Math.sin(p.yaw), z: Math.cos(p.yaw) });
const winding = (p) => p.windup > 0;
const skidding = (p) => p.stagger > 0;
const braced = (p) => p.out === null && !winding(p) && !skidding(p) && p.still >= BRACE_SETTLE;

function covers(p, other, reach) {
  const dx = other.x - p.x;
  const dz = other.z - p.z;
  const gap = Math.hypot(dx, dz);
  if (gap > reach || gap < 1e-4) return false;
  const f = ahead(p);
  return (dx * f.x + dz * f.z) / gap >= SHOVE_CONE;
}

/** The section under a point: -1 on the core, null off the ledge. */
function sectionAt(state, x, z) {
  const out = Math.hypot(x, z);
  if (out <= state.core) return -1;
  const r = state.rings.find((ring) => out > ring.inner && out <= ring.outer);
  if (!r) return null;
  const around = (((Math.atan2(z, x) - r.turn) % TAU) + TAU) % TAU;
  return r.first + Math.min(r.count - 1, Math.floor(around / (TAU / r.count)));
}

function holds(state, x, z) {
  const s = sectionAt(state, x, z);
  return s === -1 || (s !== null && state.sections[s].state <= CRACKING);
}

function sound(state, x, z) {
  const s = sectionAt(state, x, z);
  return s === -1 || (s !== null && state.sections[s].state === SOLID);
}

/** How far from a point the nearest unsound ground is, and which way. */
function nearestDrop(state, x, z) {
  for (let step = 1; step <= 7; step++) {
    const reach = step * 0.5;
    let found = null;
    for (let d = 0; d < 12; d++) {
      const a = (TAU * d) / 12;
      const dx = Math.cos(a);
      const dz = Math.sin(a);
      if (!sound(state, x + dx * reach, z + dz * reach)) found = found ? { x: found.x + dx, z: found.z + dz } : { x: dx, z: dz };
    }
    if (found) {
      const l = Math.hypot(found.x, found.z);
      const o = Math.max(1e-3, Math.hypot(x, z));
      return { margin: reach, way: l < 1e-3 ? { x: x / o, z: z / o } : { x: found.x / l, z: found.z / l } };
    }
  }
  const o = Math.max(1e-3, Math.hypot(x, z));
  return { margin: 4, way: { x: x / o, z: z / o } };
}

/** The nearest ground that is not about to go, leaning toward the middle. */
function safeSpot(state, from) {
  let spot = { x: 0, z: 0 };
  let best = Math.hypot(from.x, from.z);
  state.sections.forEach((s, i) => {
    if (s.state !== SOLID) return;
    const r = state.rings[s.ring];
    const a = r.turn + (TAU * (i - r.first + 0.5)) / r.count;
    const out = (r.inner + r.outer) / 2;
    const at = { x: Math.cos(a) * out, z: Math.sin(a) * out };
    const cost = dist(at, from) + (s.ring + 1) * 1.2;
    if (cost < best) {
      best = cost;
      spot = at;
    }
  });
  return spot;
}

export default defineGame({
  meta: {
    name: 'Ledge Shuffle',
    players: [2, 8],
    controls: 'move_action',
    seconds: SECONDS,
    goal: 'Shove rivals off the crumbling ledge',
    win: 'The last one still on the ledge wins',
    lose: 'Fall off the ledge and you are out',
    rules: 'Press action to wind up a shove that sends whoever is in front of you skidding. Stand still to brace: a shove barely moves you, and the shover bounces off. The ledge crumbles from the rim in, each section cracking a moment before it drops. A rail holds the rim until the first of it falls.',
  },

  setup(ctx) {
    const size = Math.sqrt(Math.max(4, ctx.seats.length) / 4);
    const core = CORE_RADIUS * size;
    const rings = [];
    const sections = [];
    let inner = core;
    RINGS.forEach((def, k) => {
      const count = Math.round(def.count * size);
      const outer = def.outer * size;
      rings.push({ inner, outer, count, turn: k * 0.37, first: sections.length });
      const order = shuffle(ctx.rand, [...Array(count).keys()]);
      const gap = (def.until - def.from) / (Math.max(2, count) - 1);
      const own = Array.from({ length: count }, () => ({ ring: k, at: 0, state: SOLID, timer: 0 }));
      order.forEach((index, slot) => {
        own[index].at = def.from + gap * slot;
      });
      sections.push(...own);
      inner = outer;
    });
    const spots = ring(ctx.seats.length, (rings[0].inner + rings[0].outer) * 0.5, 0.35);
    return {
      core,
      baseCore: core,
      rings,
      sections,
      brains: {},
      players: ctx.seats.map((s, i) => ({
        seat: s.seat,
        ...body(spots[i].x, spots[i].z, { r: 0.55 * s.body.radius, mass: s.body.mass, yaw: Math.atan2(-spots[i].x, -spots[i].z) }),
        speed: s.body.speed,
        y: 0,
        vy: 0,
        windup: 0,
        cooldown: 0,
        stagger: 0,
        still: 0,
        out: null,
        hitBy: null,
        knockoffs: 0,
      })),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    const t = ctx.time;
    const worn = Math.min(1, Math.max(0, (t - CORE_SHRINK[0]) / (CORE_SHRINK[1] - CORE_SHRINK[0])));
    state.core = state.baseCore + (CORE_MIN - state.baseCore) * worn;
    for (const s of state.sections) {
      if (s.state === SOLID && t >= s.at) {
        s.state = CRACKING;
        s.timer = CRACK_S;
        ctx.emit({ kind: 'crack' });
      } else if (s.state === CRACKING) {
        s.timer -= dt;
        if (s.timer <= 0) {
          s.state = FALLING;
          s.timer = FALL_S;
          ctx.emit({ kind: 'drop' });
        }
      } else if (s.state === FALLING) {
        s.timer -= dt;
        if (s.timer <= 0) s.state = GONE;
      }
    }

    const thrown = [];
    for (const p of state.players) {
      if (p.out !== null) {
        if (p.y > OUT_DEPTH) {
          p.vy -= GRAVITY * dt;
          p.y += p.vy * dt;
          p.x += p.vx * dt;
          p.z += p.vz * dt;
        }
        continue;
      }
      p.cooldown = Math.max(0, p.cooldown - dt);
      if (skidding(p)) {
        p.stagger = Math.max(0, p.stagger - dt);
        p.windup = 0;
        p.still = 0;
        const keep = Math.exp(-SLIDE_DRAG * dt);
        p.vx *= keep;
        p.vz *= keep;
        p.x += p.vx * dt;
        p.z += p.vz * dt;
        continue;
      }
      const input = ctx.input(p.seat);
      const stick = input.move;
      const push = Math.hypot(stick.x, stick.z);
      if (input.pressed('action') && p.cooldown === 0 && !winding(p)) {
        p.windup = WINDUP_S;
        p.cooldown = SHOVE_COOLDOWN;
        if (push > 0.2) p.yaw = Math.atan2(stick.x, stick.z);
        ctx.emit({ kind: 'windup' });
      }
      run(p, stick, dt, RUN * p.speed * (winding(p) ? WINDUP_PACE : 1));
      if (!winding(p) && push > 0.2) p.yaw = Math.atan2(stick.x, stick.z);
      p.still = push < STILL_STICK && !winding(p) ? p.still + dt : 0;
      if (winding(p)) {
        p.windup -= dt;
        if (p.windup <= 0) {
          p.windup = 0;
          thrown.push(p);
        }
      }
    }

    // Someone braced does not give ground, so walking into them is no way round the brace.
    for (let i = 0; i < state.players.length; i++) {
      for (let j = i + 1; j < state.players.length; j++) {
        const a = state.players[i];
        const b = state.players[j];
        if (a.out !== null || b.out !== null) continue;
        const dx = b.x - a.x;
        const dz = b.z - a.z;
        const gap = Math.hypot(dx, dz);
        if (gap >= BODY_GAP || gap < 1e-4) continue;
        const shareA = braced(a) && !braced(b) ? 0 : !braced(a) && braced(b) ? 1 : 0.5;
        const overlap = BODY_GAP - gap;
        a.x -= (dx / gap) * overlap * shareA;
        a.z -= (dz / gap) * overlap * shareA;
        b.x += (dx / gap) * overlap * (1 - shareA);
        b.z += (dz / gap) * overlap * (1 - shareA);
      }
    }

    for (const me of thrown) {
      if (me.out !== null || skidding(me)) continue;
      const f = ahead(me);
      const from = { x: me.x, z: me.z };
      me.vx += f.x * LUNGE_SPEED;
      me.vz += f.z * LUNGE_SPEED;
      let landed = false;
      let blocked = false;
      for (const other of state.players) {
        if (other === me || other.out !== null || !covers({ ...from, yaw: me.yaw }, other, SHOVE_REACH)) continue;
        const n = toward(from, other);
        const at = { x: (from.x + other.x) / 2, z: (from.z + other.z) / 2 };
        if (braced(other)) {
          blocked = true;
          other.vx += n.x * SHOVE_SPEED * BRACED_TAKES;
          other.vz += n.z * SHOVE_SPEED * BRACED_TAKES;
          me.vx = -n.x * RECOIL_SPEED;
          me.vz = -n.z * RECOIL_SPEED;
          me.stagger = RECOIL_STAGGER / me.mass;
          me.hitBy = { seat: other.seat, at: ctx.time };
          ctx.emit({ kind: 'block', ...at });
        } else {
          landed = true;
          other.vx = n.x * SHOVE_SPEED + other.vx * 0.2;
          other.vz = n.z * SHOVE_SPEED + other.vz * 0.2;
          other.stagger = SHOVE_STAGGER / other.mass;
          other.windup = 0;
          other.still = 0;
          other.hitBy = { seat: me.seat, at: ctx.time };
          ctx.emit({ kind: 'hit', ...at });
        }
      }
      if (!landed && !blocked) ctx.emit({ kind: 'miss' });
    }

    // A rail holds the rim until its first section drops, so nobody is out before the ledge starts to go.
    if (t < RINGS[2].from + CRACK_S) {
      const rim = state.rings[2].outer - 0.3;
      for (const p of state.players) {
        const out = Math.hypot(p.x, p.z);
        if (p.out !== null || out <= rim) continue;
        p.x *= rim / out;
        p.z *= rim / out;
        const away = (p.vx * p.x + p.vz * p.z) / rim;
        if (away > 0) {
          p.vx -= (away * p.x) / rim;
          p.vz -= (away * p.z) / rim;
        }
      }
    }

    for (const p of state.players) {
      if (p.out !== null || holds(state, p.x, p.z)) continue;
      p.out = ctx.time;
      p.vy = 1.4;
      p.stagger = 0;
      p.windup = 0;
      if (p.hitBy && ctx.time - p.hitBy.at <= CREDIT_S) {
        const by = state.players.find((q) => q.seat === p.hitBy.seat);
        if (by) by.knockoffs += 1;
      }
      ctx.emit({ kind: 'over', x: p.x, z: p.z });
    }

    const standing = state.players.filter((p) => p.out === null).length;
    if (standing <= 1 || ctx.time >= SECONDS) ctx.end(rankOuts(state.players));
  },

  bot(state, seat, ctx) {
    const me = state.players.find((p) => p.seat === seat);
    if (me.out !== null || skidding(me)) return {};
    const level = ctx.skill(seat);
    const reaction = 0.12 + (1 - level) * 0.85;
    const aimError = 0.03 + (1 - level) * 0.42;
    const hesitation = (1 - level) * 0.55;
    const rivals = state.players.filter((p) => p.seat !== seat && p.out === null);
    const brain =
      state.brains[seat] ||
      (state.brains[seat] = { target: null, think: 0, wobble: 0, pause: 0, aim: null, saw: null, dodge: false, guard: false });
    brain.think -= ctx.dt;
    brain.pause -= ctx.dt;
    if (brain.think <= 0) {
      brain.think = 0.3 + ctx.rand() * 0.3 + reaction * 0.4;
      brain.wobble = (ctx.rand() * 2 - 1) * aimError * 0.6;
      if (ctx.rand() < hesitation * 0.35) brain.pause = 0.3 + ctx.rand() * 0.5;
      brain.guard = nearestDrop(state, me.x, me.z).margin < 3 && ctx.rand() < 0.15 + level * 0.45;
      // Whoever is nearest a drop, with a nudge toward whoever is near; someone braced is a poor mark.
      let best = Infinity;
      brain.target = null;
      for (const r of rivals) {
        const cost = nearestDrop(state, r.x, r.z).margin * 1.5 + dist(me, r) * 0.7 + (braced(r) ? 2.5 : 0);
        if (cost < best) {
          best = cost;
          brain.target = r.seat;
        }
      }
    }

    const { margin, way } = nearestDrop(state, me.x, me.z);
    const threat = rivals.find((r) => winding(r) && covers(r, me, SHOVE_REACH + 0.6));
    if (threat && brain.saw !== threat.seat) {
      brain.saw = threat.seat;
      brain.dodge = ctx.rand() < 0.15 + level * 0.6;
    } else if (!threat) brain.saw = null;

    let fire = false;
    let stick;
    if (!sound(state, me.x, me.z) || margin < 1) {
      brain.aim = null;
      stick = toward(me, safeSpot(state, me));
    } else if (threat && brain.dodge) {
      if (braced(me) && margin > 1.5) stick = { x: 0, z: 0 };
      else {
        // Step out of the cone, to whichever side is further from a drop.
        const f = ahead(threat);
        const s = { x: -f.z, z: f.x };
        const side = s.x * way.x + s.z * way.z > 0 ? -1 : 1;
        stick = { x: s.x * side, z: s.z * side };
      }
    } else if (brain.pause > 0 || (brain.guard && rivals.some((r) => dist(r, me) < 3.5))) {
      stick = { x: 0, z: 0 };
    } else {
      const mark = rivals.find((r) => r.seat === brain.target);
      if (!mark) stick = toward(me, { x: 0, z: 0 });
      else {
        const gap = dist(me, mark);
        // Get on the far side of the mark from the drop nearest them, then close in.
        const drop = nearestDrop(state, mark.x, mark.z).way;
        const t = toward(me, mark);
        const linedUp = t.x * drop.x + t.z * drop.z > 0.35;
        let approach = toward(me, mark);
        if (!linedUp && gap <= 4.5) {
          const stage = { x: mark.x - drop.x * 1.7, z: mark.z - drop.z * 1.7 };
          if (sound(state, stage.x, stage.z)) approach = toward(me, stage);
        }
        if (braced(mark) && gap <= SHOVE_REACH) stick = { x: 0, z: 0 };
        else if (gap <= SHOVE_REACH * 0.9 && (linedUp || gap < 1.6)) {
          if (brain.aim === null) brain.aim = reaction * 0.5;
          if (brain.aim <= 0 && me.cooldown === 0 && !winding(me)) {
            fire = true;
            brain.aim = null;
          } else brain.aim -= ctx.dt;
          stick = toward(me, mark);
        } else {
          brain.aim = null;
          stick = approach;
        }
      }
    }
    const c = Math.cos(brain.wobble);
    const s = Math.sin(brain.wobble);
    const pace = 0.62 + 0.38 * level;
    return { move: { x: (stick.x * c - stick.z * s) * pace, z: (stick.x * s + stick.z * c) * pace }, action: fire };
  },

  view(state, v) {
    v.water();
    let reach = state.core;
    state.sections.forEach((s) => {
      if (s.state !== GONE) reach = Math.max(reach, state.rings[s.ring].outer);
    });
    const framed = Math.max(reach, 6);
    v.camera.frame(framed + 2, framed + 2, 56);
    v.disc('core', 0, 0, state.core, { color: 'stone', height: 0.6, y: -0.6 });
    state.sections.forEach((s, i) => {
      if (s.state === GONE) return;
      const r = state.rings[s.ring];
      const a = r.turn + (TAU * (i - r.first + 0.5)) / r.count;
      const shake = s.state === CRACKING ? Math.sin(v.time * 40 + i) * 0.05 : 0;
      const y = s.state === FALLING ? -0.6 - (FALL_S - s.timer) * 6 : -0.6 + shake + (i % 2) * 0.01;
      const color = s.state === CRACKING ? 'danger' : s.ring === 0 ? 'stone' : s.ring === 1 ? 'sand' : 'wood';
      // Two slabs per section, each as wide as its outer edge, so the ring shows no gaps.
      const step = (r.outer - r.inner) / 2;
      for (let k = 0; k < 2; k++) {
        const mid = r.inner + step * (k + 0.5);
        const span = (TAU * (r.inner + step * (k + 1))) / r.count;
        v.box(`s${i}-${k}`, Math.cos(a) * mid, Math.sin(a) * mid, span, step - (k ? 0.12 : 0), { h: 0.6, y, yaw: Math.PI / 2 - a, color });
      }
    });
    if (v.time < RINGS[2].from + CRACK_S) {
      const rim = state.rings[2].outer - 0.15;
      for (let i = 0; i < 32; i++) {
        const a = (TAU * i) / 32;
        v.box(`rail${i}`, Math.cos(a) * rim, Math.sin(a) * rim, 0.22, 0.22, { h: 0.8, color: 'wood' });
      }
    }
    for (const p of state.players) {
      const pose = p.out !== null ? 'fall' : skidding(p) ? 'wave' : winding(p) ? 'play' : braced(p) ? 'sit' : Math.hypot(p.vx, p.vz) > 0.8 ? 'ride' : 'idle';
      v.player(p.seat, p, { pose, y: Math.max(OUT_DEPTH, p.y), hidden: p.out !== null && v.time - p.out > 1.5 });
      if (winding(p)) {
        const f = ahead(p);
        v.marker(`w${p.seat}`, p.x + f.x * 1.3, p.z + f.z * 1.3, 0.6, { color: 'seat', seat: p.seat, y: 0.02 });
      }
    }
    const cracking = state.sections.some((s) => s.state === CRACKING);
    v.hud({
      objective: 'Shove them off. Last one up wins.',
      alert: state.core < state.baseCore - 0.01 ? 'The last stone is wearing away' : cracking ? 'The ledge is cracking' : null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({ seat: p.seat, up: p.out === null, score: p.knockoffs })),
    });
  },

  effect(e, v) {
    if (e.kind === 'hit') {
      v.sound('hit');
      v.burst(e.x, e.z, 'snow');
    } else if (e.kind === 'block') {
      v.sound('blocked');
      v.burst(e.x, e.z, 'stone');
    } else if (e.kind === 'over') {
      v.sound('splash');
      v.burst(e.x, e.z, 'water');
    } else if (e.kind === 'crack') v.sound('crack');
    else if (e.kind === 'drop') v.sound('thud');
  },
});
