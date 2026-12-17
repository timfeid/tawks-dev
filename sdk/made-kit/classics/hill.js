import { defineGame } from '@tawks/made-kit';

const RADIUS = 20;
const PEAK = 7.5;
const SUMMIT = 3.6;
const SECONDS = 60;
const WALK = 16;
const RUN_POWER = 0.95;
const DRAG = 3.4;
const SLIDE = 13;
const SHOVE = 9;
const BUMP = 1.5;
const CLIMB_BACK = 3;
const TERRACES = 14;

const crowd = (n) => Math.sqrt(Math.max(4, n) / 4);

function ground(x, z, size) {
  const reach = Math.hypot(x, z) / (RADIUS * size);
  if (reach >= 1) return 0;
  const f = 1 - reach;
  return PEAK * size * f * f * (3 - 2 * f);
}

const onSummit = (p, state) => p.out <= 0 && Math.hypot(p.x, p.z) <= SUMMIT * state.size;

export default defineGame({
  meta: {
    name: 'King of the Hill',
    players: [2, 8],
    controls: 'move',
    seconds: SECONDS,
    goal: 'Stand on the summit for as long as you can',
    win: 'Most seconds on the summit when time runs out wins',
    rules: 'The hill falls away from the middle, so the slope keeps pushing you downhill. Run into rivals to shove them off the top. Slide off the bottom and you take a few seconds to climb back on.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    const size = crowd(n);
    const rim = RADIUS * size;
    return {
      size,
      players: ctx.seats.map((s, i) => {
        const a = (i / n) * Math.PI * 2;
        return {
          seat: s.seat,
          slot: i,
          x: Math.cos(a) * (rim - 4),
          z: Math.sin(a) * (rim - 4),
          vx: 0,
          vz: 0,
          yaw: 0,
          r: 0.5 * s.body.radius,
          mass: s.body.mass,
          speed: s.body.speed,
          held: 0,
          out: 0,
        };
      }),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    const size = state.size;
    const radius = RADIUS * size;
    for (const p of state.players) {
      if (p.out > 0) {
        p.out -= dt;
        if (p.out <= 0) {
          const a = Math.atan2(p.z, p.x);
          p.x = Math.cos(a) * (radius - 1.5);
          p.z = Math.sin(a) * (radius - 1.5);
          p.vx = 0;
          p.vz = 0;
        }
        continue;
      }
      const stick = ctx.input(p.seat).move;
      const pace = WALK * Math.pow(p.speed, RUN_POWER);
      p.vx += stick.x * pace * dt;
      p.vz += stick.z * pace * dt;
      const step = 0.6;
      const sx = (ground(p.x + step, p.z, size) - ground(p.x - step, p.z, size)) / (2 * step);
      const sz = (ground(p.x, p.z + step, size) - ground(p.x, p.z - step, size)) / (2 * step);
      p.vx -= (sx * SLIDE * dt) / p.mass;
      p.vz -= (sz * SLIDE * dt) / p.mass;
      const drag = Math.max(0, 1 - DRAG * dt);
      p.vx *= drag;
      p.vz *= drag;
      const sp = Math.hypot(p.vx, p.vz);
      if (sp > pace) {
        p.vx *= pace / sp;
        p.vz *= pace / sp;
      }
      p.x += p.vx * dt;
      p.z += p.vz * dt;
      if (Math.hypot(stick.x, stick.z) > 0.1) p.yaw = Math.atan2(stick.x, stick.z);
      if (Math.hypot(p.x, p.z) > radius) {
        p.out = CLIMB_BACK * (1 - 0.54 * (p.mass - 1));
        ctx.emit({ kind: 'off' });
      }
    }

    const ps = state.players;
    for (let i = 0; i < ps.length; i++) {
      for (let j = i + 1; j < ps.length; j++) {
        const a = ps[i];
        const b = ps[j];
        if (a.out > 0 || b.out > 0) continue;
        const dx = b.x - a.x;
        const dz = b.z - a.z;
        const apart = Math.hypot(dx, dz);
        const contact = BUMP * (a.r + b.r);
        if (apart >= contact || apart <= 0.001) continue;
        const nx = dx / apart;
        const nz = dz / apart;
        const closing = (a.vx - b.vx) * nx + (a.vz - b.vz) * nz;
        const push = SHOVE + Math.max(0, closing);
        const total = a.mass + b.mass;
        const as = b.mass / total;
        const bs = a.mass / total;
        a.vx -= nx * push * as;
        a.vz -= nz * push * as;
        b.vx += nx * push * bs;
        b.vz += nz * push * bs;
        const gap = contact - apart;
        a.x -= nx * gap * as;
        a.z -= nz * gap * as;
        b.x += nx * gap * bs;
        b.z += nz * gap * bs;
        ctx.emit({ kind: 'shove' });
      }
    }

    for (const p of ps) if (onSummit(p, state)) p.held += dt;

    if (ctx.time >= SECONDS) {
      const groups = [];
      let last = null;
      for (const p of ps.slice().sort((a, b) => b.held - a.held)) {
        if (groups.length && Math.abs(last - p.held) < 0.1) groups[groups.length - 1].push(p.seat);
        else groups.push([p.seat]);
        last = p.held;
      }
      ctx.end(groups);
    }
  },

  bot(state, seat, ctx) {
    const me = state.players.find((p) => p.seat === seat);
    const skill = ctx.skill(seat);
    const summit = SUMMIT * state.size;
    let holder = null;
    let best = Infinity;
    for (const o of state.players) {
      if (o.seat === seat || !onSummit(o, state)) continue;
      const d = Math.hypot(o.x - me.x, o.z - me.z);
      if (d < best) {
        best = d;
        holder = o;
      }
    }
    const a = (Math.PI * 2 * me.slot) / state.players.length;
    const safe = { x: Math.cos(a) * summit * 0.55, z: Math.sin(a) * summit * 0.55 };
    const discipline = Math.min(1, Math.max(0, (skill - 0.25) / 0.65));
    const tx = holder ? holder.x * (1 - discipline) + safe.x * discipline : safe.x * discipline;
    const tz = holder ? holder.z * (1 - discipline) + safe.z * discipline : safe.z * discipline;
    const dx = tx - me.x;
    const dz = tz - me.z;
    const far = Math.max(0.001, Math.hypot(dx, dz));
    const wobble = (1 - skill) * 0.7;
    const jitter = () => (ctx.rand() * 2 - 1) * wobble;
    const clamp1 = (n) => Math.max(-1, Math.min(1, n));
    return { move: { x: clamp1(dx / far + jitter()), z: clamp1(dz / far + jitter()) } };
  },

  view(state, v) {
    const size = state.size;
    const radius = RADIUS * size;
    v.ground('grass');
    v.camera.frame(radius + 4, radius + 4, 46);
    for (let i = 0; i < TERRACES; i++) {
      const r = radius * (1 - i / TERRACES);
      const top = ground(r, 0, size);
      v.disc(`t${i}`, 0, 0, r, { color: i < 2 ? 'stone' : 'grass', height: Math.max(0.05, top) });
    }
    v.disc('summit', 0, 0, SUMMIT * size, { color: 'gold', height: 0.06, y: PEAK * size - 0.05 });
    v.box('pole', 0, 0, 0.18, 0.18, { h: 3.2, y: PEAK * size, color: 'wood' });
    v.box('flag', 0.55, 0, 1, 0.08, { h: 0.6, y: PEAK * size + 2.5, color: 'red' });
    let king = null;
    for (const p of state.players) {
      const top = onSummit(p, state);
      if (top && (!king || p.held > king.held)) king = p;
      v.player(p.seat, p, { y: ground(p.x, p.z, size), pose: top ? 'cheer' : 'idle', hidden: p.out > 0 });
    }
    const kingName = king ? (v.seats.find((s) => s.seat === king.seat) || { name: 'Someone' }).name : null;
    v.hud({
      objective: 'Hold the summit. Keep walking into the slope.',
      alert: kingName ? `${kingName} holds the top` : null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({ seat: p.seat, score: Math.floor(p.held), label: p.out > 0 ? 'climbing back' : null })),
    });
  },

  effect(e, v) {
    if (e.kind === 'off') v.sound('lose');
    else v.sound('bump');
  },
});
