import { defineGame, ring, body, dist, norm, rankOuts } from '@tawks/made-kit';

const RADIUS = 11;
const MIN_RADIUS = 2.9;
const SHRINK_FROM = 14;
const SHRINK_UNTIL = 58;
const SECONDS = 75;
const RUN = 8.5;
// A touch closing slower than this just moves the two apart.
const SHOVE_FLOOR = 1.4;
const SHOVE_GAIN = 1.15;
const STAGGER_PER_SPEED = 0.035;
const STAGGER_MAX = 0.38;
const SLIDE_DRAG = 1.1;
const GRAVITY = 22;
const OUT_DEPTH = -9;
const REACH = 1.1;
const EDGE_CARE = 1.9;
const STAGE_BACK = 3.2;

const sizeFor = (n) => Math.sqrt(Math.max(4, n) / 4);
const radiusAt = (state, t) => {
  const closed = Math.min(1, Math.max(0, (t - SHRINK_FROM) / (SHRINK_UNTIL - SHRINK_FROM)));
  return (RADIUS + (MIN_RADIUS - RADIUS) * closed) * state.size;
};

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
const turn = (v, a) => ({ x: v.x * Math.cos(a) - v.z * Math.sin(a), z: v.x * Math.sin(a) + v.z * Math.cos(a) });
// A hit rattles whoever took it, shover included, so nobody can lean a rival off the edge.
const staggerFor = (hit) => Math.min(STAGGER_MAX, Math.abs(hit) * STAGGER_PER_SPEED);

export default defineGame({
  meta: {
    name: 'Sumo',
    players: [2, 8],
    controls: 'move',
    seconds: SECONDS,
    goal: 'Run into rivals to shove them off the platform',
    win: 'The last one still on the platform wins',
    lose: 'Step off the edge and you are out',
    rules: 'Everyone shares one round platform that keeps shrinking. Run into a rival to send them skidding; the faster you hit, the further they go. A standing target takes the whole hit.',
  },

  setup(ctx) {
    const size = sizeFor(ctx.seats.length);
    const spots = ring(ctx.seats.length, RADIUS * size * 0.6, 0.35);
    return {
      size,
      radius: RADIUS * size,
      bumps: {},
      brains: {},
      players: ctx.seats.map((s, i) => ({
        seat: s.seat,
        ...body(spots[i].x, spots[i].z, { r: 0.55 * s.body.radius, mass: s.body.mass }),
        speed: s.body.speed,
        y: 0,
        vy: 0,
        stagger: 0,
        out: null,
      })),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    state.radius = radiusAt(state, ctx.time);
    for (const k in state.bumps) {
      state.bumps[k] -= dt;
      if (state.bumps[k] <= 0) delete state.bumps[k];
    }
    for (const p of state.players) {
      if (p.out !== null) {
        if (p.y <= OUT_DEPTH) continue;
        p.vy -= GRAVITY * dt;
        p.y += p.vy * dt;
        const keep = Math.exp(-0.6 * dt);
        p.vx *= keep;
        p.vz *= keep;
        p.x += p.vx * dt;
        p.z += p.vz * dt;
        continue;
      }
      p.stagger = Math.max(0, p.stagger - dt);
      if (p.stagger > 0) {
        const keep = Math.exp(-SLIDE_DRAG * dt);
        p.vx *= keep;
        p.vz *= keep;
        p.x += p.vx * dt;
        p.z += p.vz * dt;
      } else run(p, ctx.input(p.seat).move, dt, RUN * p.speed);
      if (Math.hypot(p.vx, p.vz) > 0.3) p.yaw = Math.atan2(p.vx, p.vz);
    }

    // Two fighters meeting trade their closing speed: each is sent back at what the other ran in with.
    const standing = state.players.filter((p) => p.out === null);
    for (let i = 0; i < standing.length; i++) {
      for (let j = i + 1; j < standing.length; j++) {
        const a = standing[i];
        const b = standing[j];
        let dx = b.x - a.x;
        let dz = b.z - a.z;
        let gap = Math.hypot(dx, dz);
        if (gap >= REACH) continue;
        if (gap < 1e-4) {
          const ang = ctx.rand() * Math.PI * 2;
          dx = Math.cos(ang) * 1e-3;
          dz = Math.sin(ang) * 1e-3;
          gap = 1e-3;
        }
        const nx = dx / gap;
        const nz = dz / gap;
        const apart = (REACH - gap) / 2;
        const intoA = a.vx * nx + a.vz * nz;
        const intoB = -(b.vx * nx + b.vz * nz);
        const closing = intoA + intoB;
        const [awayA, awayB] = closing > SHOVE_FLOOR ? [intoB * SHOVE_GAIN, intoA * SHOVE_GAIN] : [-intoA, -intoB];
        const hitA = -awayA - intoA;
        const hitB = awayB + intoB;
        a.x -= nx * apart;
        a.z -= nz * apart;
        a.vx += nx * hitA;
        a.vz += nz * hitA;
        a.stagger = Math.max(a.stagger, staggerFor(hitA) / a.mass);
        b.x += nx * apart;
        b.z += nz * apart;
        b.vx += nx * hitB;
        b.vz += nz * hitB;
        b.stagger = Math.max(b.stagger, staggerFor(hitB) / b.mass);
        if (closing <= SHOVE_FLOOR) continue;
        const pair = `${Math.min(a.seat, b.seat)}-${Math.max(a.seat, b.seat)}`;
        if (state.bumps[pair]) continue;
        state.bumps[pair] = 0.12;
        ctx.emit({ kind: 'bump', x: (a.x + b.x) / 2, z: (a.z + b.z) / 2, hard: closing > RUN * 1.2 });
      }
    }

    for (const p of standing) {
      if (Math.hypot(p.x, p.z) <= state.radius) continue;
      p.out = ctx.time;
      p.vy = 1.4;
      p.stagger = 0;
      ctx.emit({ kind: 'over', x: p.x, z: p.z });
    }

    const left = state.players.filter((p) => p.out === null).length;
    if (left <= 1 || ctx.time >= SECONDS) ctx.end(rankOuts(state.players));
  },

  bot(state, seat, ctx) {
    const me = state.players.find((p) => p.seat === seat);
    if (me.out !== null) return {};
    const level = ctx.skill(seat);
    const reaction = 0.12 + (1 - level) * 0.85;
    const aimError = 0.03 + (1 - level) * 0.42;
    const hesitation = (1 - level) * 0.55;
    const radius = state.radius;
    const rivals = state.players.filter((p) => p.seat !== seat && p.out === null);
    const brain = state.brains[seat] || (state.brains[seat] = { target: null, think: 0, wobble: 0, pause: 0 });
    brain.think -= ctx.dt;
    brain.pause -= ctx.dt;
    if (brain.think <= 0) {
      brain.think = 0.25 + ctx.rand() * 0.35 + reaction * 0.4;
      const w = aimError * 0.7;
      brain.wobble = (ctx.rand() * 2 - 1) * w;
      if (ctx.rand() < hesitation * 0.4) brain.pause = 0.2 + ctx.rand() * 0.4;
      // Whoever is nearest the rim, with a nudge toward whoever is near.
      let best = Infinity;
      brain.target = null;
      for (const r of rivals) {
        const cost = (radius - Math.hypot(r.x, r.z)) * 1.5 + dist(me, r) * 0.7;
        if (cost < best) {
          best = cost;
          brain.target = r.seat;
        }
      }
    }
    const out = Math.hypot(me.x, me.z);
    const safe = Math.max(radius - EDGE_CARE, radius * 0.45);
    let pressing = null;
    let near = Infinity;
    for (const r of rivals) {
      const d = dist(me, r);
      if (d < 3 && Math.hypot(r.x, r.z) < out - 0.4 && d < near) {
        near = d;
        pressing = r;
      }
    }
    const centre = { x: 0, z: 0 };
    let stick;
    if (out > safe) stick = toward(me, centre);
    else if (brain.pause > 0) stick = { x: 0, z: 0 };
    else if (pressing) {
      // The inside of a shove is the winning side, so give ground sideways instead of trading the hit.
      const off = toward(pressing, me);
      const inward = toward(me, centre);
      let side = { x: -off.z, z: off.x };
      if (side.x * inward.x + side.z * inward.z < 0) side = { x: -side.x, z: -side.z };
      stick = { x: side.x * 0.8 + inward.x * 0.6, z: side.z * 0.8 + inward.z * 0.6 };
    } else {
      const mark = rivals.find((r) => r.seat === brain.target);
      if (!mark) stick = toward(me, centre);
      else {
        // Get on the inside of the mark, then run out through them.
        const lead = { x: mark.x + mark.vx * 0.28, z: mark.z + mark.vz * 0.28 };
        const lo = Math.hypot(lead.x, lead.z);
        let aim = toward(me, lead);
        if (lo >= 1) {
          const o = { x: lead.x / lo, z: lead.z / lo };
          const lined = aim.x * o.x + aim.z * o.z;
          if (!(lined > 0.5 || dist(me, lead) < 2.4)) aim = toward(me, { x: lead.x - o.x * STAGE_BACK, z: lead.z - o.z * STAGE_BACK });
        }
        stick = turn(aim, brain.wobble);
      }
    }
    const pace = 0.62 + 0.38 * level;
    return { move: { x: stick.x * pace, z: stick.z * pace } };
  },

  view(state, v) {
    v.water();
    const framed = Math.max(state.radius, 7);
    v.camera.frame(framed + 2, framed + 2, 54);
    v.disc('rim', 0, 0, state.radius + 0.3, { color: 'danger', height: 0.5, y: -0.52 });
    v.disc('platform', 0, 0, state.radius, { color: 'sand', height: 0.5, y: -0.5 });
    v.disc('ring', 0, 0, Math.min(state.radius, 2.2 * state.size), { color: 'wood', height: 0.02, y: 0 });
    for (const p of state.players) {
      const pose = p.out !== null ? 'fall' : p.stagger > 0 ? 'wave' : Math.hypot(p.vx, p.vz) > 0.8 ? 'ride' : 'idle';
      v.player(p.seat, p, { pose, y: Math.max(OUT_DEPTH, p.y), hidden: p.out !== null && v.time - p.out > 1.5 });
    }
    const shrinking = v.time >= SHRINK_FROM && v.time < SHRINK_UNTIL;
    v.hud({
      objective: 'Run through rivals to shove them off.',
      alert: shrinking ? 'The platform is shrinking' : null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({ seat: p.seat, up: p.out === null })),
    });
  },

  effect(e, v) {
    if (e.kind === 'over') {
      v.sound('splash');
      v.burst(e.x, e.z, 'water');
    } else {
      v.sound(e.hard ? 'hit' : 'bump');
      v.burst(e.x, e.z, 'snow');
    }
  },
});
