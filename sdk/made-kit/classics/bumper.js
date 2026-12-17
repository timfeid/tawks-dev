import { defineGame } from '@tawks/made-kit';

const ARENA_R = 9;
const MIN_R = 5;
const BALL_R = 0.85;
const SECONDS = 60;
const SHRINK_AT = 25;
const WATER_Y = -3;
const ACCEL = 10.5;
const MAX_SPEED = 11;
const COAST_DRAG = 1.4;
const ROLL_DRAG = 0.22;
const OVERSPEED_DRAG = 2;
const BUMP_MIN = 0.4;
const RECOVERY_S = 0.8;
const GRAVITY = 22;
const OUT_DEPTH = -9;

const crowd = (n) => Math.sqrt(Math.max(4, n) / 4);
const reaction = (s) => 0.12 + (1 - s) * 0.85;
const aimError = (s) => 0.03 + (1 - s) * 0.42;
const hesitation = (s) => (1 - s) * 0.55;
const between = (rand, lo, hi) => lo + rand() * (hi - lo);

function radiusAt(state, t) {
  const full = ARENA_R * state.size;
  if (t <= SHRINK_AT) return full;
  const k = Math.min(1, (t - SHRINK_AT) / (SECONDS - SHRINK_AT));
  return full * (1 - k) + MIN_R * k;
}

export default defineGame({
  meta: {
    name: 'Bumper Balls',
    players: [2, 8],
    controls: 'move',
    seconds: SECONDS,
    goal: 'Roll into rivals and bump them into the water',
    win: 'The last ball on the platform wins',
    lose: 'Roll off the edge and you are out',
    rules: 'Everyone rides a ball on a round platform over the water. Ram the others off. A hard hit gives you a moment of extra grip to lean back from the rim. The platform shrinks after 25 seconds.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    const size = crowd(n);
    return {
      size,
      radius: ARENA_R * size,
      cool: {},
      brains: {},
      balls: ctx.seats.map((s, i) => {
        const a = (Math.PI * 2 * i) / n + Math.PI / 4;
        const d = ARENA_R * size * 0.55;
        return {
          seat: s.seat,
          x: Math.cos(a) * d,
          z: Math.sin(a) * d,
          vx: 0,
          vz: 0,
          y: 0,
          vy: 0,
          yaw: 0,
          mass: s.body.mass,
          speed: s.body.speed,
          state: 'rolling',
          out: null,
          recovery: 0,
        };
      }),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    state.radius = radiusAt(state, ctx.time);
    for (const k in state.cool) state.cool[k] -= dt;

    for (const b of state.balls) {
      if (b.state === 'rolling') {
        b.recovery = Math.max(0, b.recovery - dt);
        const stick = ctx.input(b.seat).move;
        const counter = b.recovery > 0 && b.vx * stick.x + b.vz * stick.z < -0.1;
        const grip = counter ? 2.8 : 1;
        const ax = stick.x * ACCEL * b.speed * grip;
        const az = stick.z * ACCEL * b.speed * grip;
        const speed = Math.hypot(b.vx, b.vz);
        const top = MAX_SPEED * b.speed;
        if (speed < top || b.vx * ax + b.vz * az < 0) {
          b.vx += ax * dt;
          b.vz += az * dt;
        }
        const pushing = Math.abs(stick.x) + Math.abs(stick.z) > 0.1;
        let drag = pushing ? ROLL_DRAG : COAST_DRAG;
        if (speed > top) drag += OVERSPEED_DRAG;
        const keep = Math.exp(-drag * dt);
        b.vx *= keep;
        b.vz *= keep;
        b.x += b.vx * dt;
        b.z += b.vz * dt;
        if (Math.hypot(b.vx, b.vz) > 0.3) b.yaw = Math.atan2(b.vx, b.vz);
      } else if (b.state === 'falling') {
        const above = b.y > WATER_Y;
        b.vy -= GRAVITY * dt;
        b.y += b.vy * dt;
        const keep = Math.exp(-0.6 * dt);
        b.vx *= keep;
        b.vz *= keep;
        b.x += b.vx * dt;
        b.z += b.vz * dt;
        if (above && b.y <= WATER_Y) ctx.emit({ kind: 'splash', x: b.x, z: b.z });
        if (b.y < OUT_DEPTH) b.state = 'out';
      }
    }

    const rolling = state.balls.filter((b) => b.state === 'rolling');
    for (let i = 0; i < rolling.length; i++) {
      for (let j = i + 1; j < rolling.length; j++) {
        const a = rolling[i];
        const b = rolling[j];
        let dx = b.x - a.x;
        let dz = b.z - a.z;
        let d = Math.hypot(dx, dz);
        if (d >= BALL_R * 2) continue;
        if (d < 1e-4) {
          const ang = ctx.rand() * Math.PI * 2;
          dx = Math.cos(ang) * 1e-3;
          dz = Math.sin(ang) * 1e-3;
          d = 1e-3;
        }
        const nx = dx / d;
        const nz = dz / d;
        const push = (BALL_R * 2 - d) / 2;
        const closing = Math.max(0, -((b.vx - a.vx) * nx + (b.vz - a.vz) * nz));
        let impulse = 0;
        if (closing > 0) {
          const restitution = Math.min(0.75, Math.max(0.35, 0.35 + (closing / MAX_SPEED) * 0.4));
          impulse = ((1 + restitution) * closing) / (1 / a.mass + 1 / b.mass);
        }
        const sum = a.mass + b.mass;
        a.x -= nx * push * ((2 * b.mass) / sum);
        a.z -= nz * push * ((2 * b.mass) / sum);
        b.x += nx * push * ((2 * a.mass) / sum);
        b.z += nz * push * ((2 * a.mass) / sum);
        a.vx -= (nx * impulse) / a.mass;
        a.vz -= (nz * impulse) / a.mass;
        b.vx += (nx * impulse) / b.mass;
        b.vz += (nz * impulse) / b.mass;
        if (impulse > 0) {
          a.recovery = RECOVERY_S;
          b.recovery = RECOVERY_S;
        }
        const pair = `${Math.min(a.seat, b.seat)}-${Math.max(a.seat, b.seat)}`;
        if (closing >= BUMP_MIN && impulse > 0 && (state.cool[pair] || 0) <= 0) {
          state.cool[pair] = 0.15;
          ctx.emit({ kind: 'bump', strength: Math.min(2, closing / MAX_SPEED), x: (a.x + b.x) / 2, z: (a.z + b.z) / 2 });
        }
      }
    }
    for (const k in state.cool) if (state.cool[k] <= -1) delete state.cool[k];

    for (const b of state.balls) {
      if (b.state !== 'rolling') continue;
      const d = Math.hypot(b.x, b.z);
      if (d <= state.radius) continue;
      if (b.recovery > 0 && d < state.radius + 0.45) {
        const edge = (state.radius - 0.02) / d;
        b.x *= edge;
        b.z *= edge;
        continue;
      }
      b.state = 'falling';
      b.vy = 1.5;
      b.out = ctx.time;
      ctx.emit({ kind: 'fall', x: b.x, z: b.z });
    }

    const falling = state.balls.some((b) => b.state === 'falling');
    const left = state.balls.filter((b) => b.state === 'rolling').length;
    if (ctx.time >= SECONDS || (left <= 1 && !falling)) {
      const order = state.balls
        .map((b) => ({ seat: b.seat, at: b.out === null ? Infinity : b.out }))
        .sort((a, b) => b.at - a.at);
      const groups = [];
      let last = null;
      for (const o of order) {
        if (groups.length && (o.at === last || Math.abs(o.at - last) < 1e-4)) groups[groups.length - 1].push(o.seat);
        else groups.push([o.seat]);
        last = o.at;
      }
      ctx.end(groups);
    }
  },

  bot(state, seat, ctx) {
    const me = state.balls.find((b) => b.seat === seat);
    if (me.state !== 'rolling') return {};
    const skill = ctx.skill(seat);
    const radius = state.radius;
    const foes = state.balls.filter((b) => b.seat !== seat && b.state === 'rolling');
    const brain = state.brains[seat] || (state.brains[seat] = { target: null, think: 0.2, wobble: 0, idle: 0 });
    brain.think -= ctx.dt;
    brain.idle -= ctx.dt;
    if (brain.think <= 0) {
      brain.think = between(ctx.rand, 0.35, 0.8) + reaction(skill) * 0.5;
      const w = 0.15 + aimError(skill);
      brain.wobble = between(ctx.rand, -w, w);
      if (ctx.rand() < 0.08 + hesitation(skill) * 0.4) brain.idle = between(ctx.rand, 0.2, 0.5);
      let best = Infinity;
      brain.target = null;
      for (const o of foes) {
        const score = (radius - Math.hypot(o.x, o.z)) * 1.4 + Math.hypot(o.x - me.x, o.z - me.z) * 0.6;
        if (score < best) {
          best = score;
          brain.target = o.seat;
        }
      }
    }
    const fromCenter = Math.hypot(me.x, me.z);
    const outward = fromCenter > 0.01 ? Math.max(0, (me.x * me.vx + me.z * me.vz) / fromCenter) : 0;
    const stopping = (outward * outward) / (2 * ACCEL);
    const target = foes.find((o) => o.seat === brain.target);
    let stick;
    if (fromCenter + stopping * (0.4 + skill * 0.6) > radius - BALL_R * skill - 0.1) {
      const lean = 1 / Math.max(0.01, fromCenter);
      const brake = 0.22 * skill;
      const x = -me.x * lean - me.vx * brake;
      const z = -me.z * lean - me.vz * brake;
      const l = Math.max(0.01, Math.hypot(x, z));
      stick = { x: x / l, z: z / l };
    } else if (brain.idle > 0) {
      stick = { x: 0, z: 0 };
    } else if (target) {
      const tx = target.x + target.vx * 0.3 - me.x;
      const tz = target.z + target.vz * 0.3 - me.z;
      const l = Math.max(0.01, Math.hypot(tx, tz));
      const c = Math.cos(brain.wobble);
      const s = Math.sin(brain.wobble);
      stick = { x: (tx / l) * c - (tz / l) * s, z: (tx / l) * s + (tz / l) * c };
    } else {
      stick = { x: -me.x * 0.1, z: -me.z * 0.1 };
    }
    const defend = Math.min(1, Math.max(0, (skill - 0.4) / 0.6)) * 0.4;
    if (defend > 0 && brain.idle <= 0 && fromCenter <= radius * 0.74) {
      let sx = -me.x * 0.18 - me.vx * 0.25;
      let sz = -me.z * 0.18 - me.vz * 0.25;
      let threat = null;
      let close = Infinity;
      for (const o of foes) {
        const g = Math.hypot(me.x - o.x - o.vx * 0.35, me.z - o.z - o.vz * 0.35);
        if (g < close) {
          close = g;
          threat = o;
        }
      }
      if (threat) {
        const dx = me.x - threat.x - threat.vx * 0.35;
        const dz = me.z - threat.z - threat.vz * 0.35;
        const gap = Math.max(0.01, Math.hypot(dx, dz));
        const avoid = Math.min(1, Math.max(0, (4 - gap) / 4)) * 1.5;
        sx += (dx / gap) * avoid;
        sz += (dz / gap) * avoid;
      }
      const sl = Math.hypot(sx, sz);
      if (sl > 0.01) {
        const x = stick.x * (1 - defend) + (sx / sl) * defend;
        const z = stick.z * (1 - defend) + (sz / sl) * defend;
        const l = Math.max(0.01, Math.hypot(x, z));
        stick = { x: x / l, z: z / l };
      }
    }
    return { move: stick };
  },

  view(state, v) {
    v.water();
    const full = ARENA_R * state.size;
    v.camera.frame(full + 1.5, full + 1.5, 55);
    v.disc('pillar', 0, 0, Math.min(3, state.radius * 0.4), { color: 'sand', y: WATER_Y, height: -WATER_Y });
    v.disc('rim', 0, 0, state.radius + 0.2, { color: 'light', y: -0.5, height: 0.45 });
    v.disc('deck', 0, 0, state.radius, { color: 'blue', y: -0.5, height: 0.5 });
    for (const b of state.balls) {
      const gone = b.state === 'out';
      v.ball(`ball${b.seat}`, b.x, b.z, BALL_R, { y: b.y, color: 'seat', seat: b.seat, hidden: gone, spin: (b.x + b.z) * 1.2 });
      v.player(b.seat, { x: b.x, z: b.z, r: 0.42, yaw: b.yaw }, {
        y: b.y + BALL_R * 2 - 0.1,
        pose: b.state === 'rolling' ? 'ride' : 'sad',
        hidden: gone,
      });
    }
    const shrinking = v.time > SHRINK_AT && v.time < SECONDS;
    v.hud({
      objective: 'Bump everyone else into the water.',
      alert: v.time > SHRINK_AT - 3 && v.time < SHRINK_AT ? 'The platform is about to shrink' : shrinking && state.radius < MIN_R + 1 ? 'Almost no room left' : null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.balls.map((b) => ({ seat: b.seat, up: b.state === 'rolling' })),
    });
  },

  effect(e, v) {
    if (e.kind === 'bump') {
      v.sound(e.strength > 0.5 ? 'hit' : 'bump');
      if (e.strength > 0.5) v.burst(e.x, e.z, 'light');
    } else if (e.kind === 'fall') {
      v.sound('lose');
    } else if (e.kind === 'splash') {
      v.sound('splash');
      v.burst(e.x, e.z, 'water');
    }
  },
});
