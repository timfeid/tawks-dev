import { defineGame } from '@tawks/made-kit';

const HALF_X = 12;
const HALF_Z = 16;
const BALL_R = 0.33;
const BALLS = 5;
const THROW_SPEED = 22;
const LIVE_S = 2.2;
const PICKUP_RANGE = 1.3;
const CATCH_RANGE = 2.6;
const OUT_S = 4;
const SECONDS = 75;
const GRAVITY = 9;
const BOUNCE = 0.45;
const ROLL_DRAG = 1.8;
const COOLDOWN = 0.35;
const AIM_DELAY = 0.45;
const PLAYER_R = 0.45;
const PLAYER_H = 1.7;
const EYE = 1.45;
const MAX_SPEED = 7;
const ACCEL = 60;
const FRICTION = 8;

const crowd = (n) => Math.sqrt(Math.max(4, n) / 4);
const crowdCount = (base, n) => Math.ceil((base * Math.max(4, n)) / 4);
const reaction = (s) => 0.12 + (1 - s) * 0.85;
const aimError = (s) => 0.03 + (1 - s) * 0.42;
const hesitation = (s) => (1 - s) * 0.55;
const between = (rand, lo, hi) => lo + rand() * (hi - lo);
const wrap = (a) => {
  const t = Math.PI * 2;
  return ((((a + Math.PI) % t) + t) % t) - Math.PI;
};
const inBlock = (b, x, z, m) => Math.abs(x - b.x) <= b.hx + m && Math.abs(z - b.z) <= b.hz + m;
const held = (state, seat) => state.balls.findIndex((b) => b.held === seat);
const find = (state, seat) => state.players.find((p) => p.seat === seat);
/** The pitch that lobs a throw far enough to land `d` away. */
const lobFor = (d) => 0.5 * Math.asin(Math.min(1, Math.max(-1, (GRAVITY * d) / (THROW_SPEED * THROW_SPEED))));

function pushOut(p, b) {
  const nx = Math.max(b.x - b.hx, Math.min(b.x + b.hx, p.x));
  const nz = Math.max(b.z - b.hz, Math.min(b.z + b.hz, p.z));
  const dx = p.x - nx;
  const dz = p.z - nz;
  const d = Math.hypot(dx, dz);
  if (d > PLAYER_R) return;
  if (d > 1e-4) {
    p.x += (dx / d) * (PLAYER_R - d);
    p.z += (dz / d) * (PLAYER_R - d);
    const into = p.vx * (dx / d) + p.vz * (dz / d);
    if (into < 0) {
      p.vx -= (dx / d) * into;
      p.vz -= (dz / d) * into;
    }
    return;
  }
  const faces = [
    [Math.abs(p.x - (b.x - b.hx)), () => (p.x = b.x - b.hx - PLAYER_R)],
    [Math.abs(b.x + b.hx - p.x), () => (p.x = b.x + b.hx + PLAYER_R)],
    [Math.abs(p.z - (b.z - b.hz)), () => (p.z = b.z - b.hz - PLAYER_R)],
    [Math.abs(b.z + b.hz - p.z), () => (p.z = b.z + b.hz + PLAYER_R)],
  ];
  faces.reduce((a, c) => (c[0] < a[0] ? c : a))[1]();
}

function moveBody(p, stick, dt, state) {
  const l = Math.hypot(stick.x, stick.z);
  const push = Math.min(1, l);
  const top = MAX_SPEED * p.speed;
  if (push > 1e-3) {
    const wx = stick.x / l;
    const wz = stick.z / l;
    const add = Math.max(0, top * push - (p.vx * wx + p.vz * wz));
    const step = Math.min(ACCEL * p.speed * dt, add);
    p.vx += wx * step;
    p.vz += wz * step;
  }
  const speed = Math.hypot(p.vx, p.vz);
  if (speed > 0) {
    const drop = speed * FRICTION * Math.min(1.2, Math.max(0.7, 2 - p.mass)) * dt;
    const keep = Math.max(0, speed - drop) / speed;
    p.vx *= keep;
    p.vz *= keep;
  }
  p.x += p.vx * dt;
  p.z += p.vz * dt;
  for (const b of state.blocks) pushOut(p, b);
  const ex = state.hx - PLAYER_R;
  const ez = state.hz - PLAYER_R;
  p.x = Math.max(-ex, Math.min(ex, p.x));
  p.z = Math.max(-ez, Math.min(ez, p.z));
}

function knockOut(state, seat, by, ctx) {
  const i = held(state, seat);
  if (i >= 0) {
    const b = state.balls[i];
    b.held = null;
    b.y = BALL_R;
    b.vx = 0;
    b.vz = 0;
  }
  const p = find(state, seat);
  p.outFor = OUT_S * (1 - 0.54 * (p.mass - 1));
  p.outs += 1;
  p.vx = 0;
  p.vz = 0;
  find(state, by).hits += 1;
  ctx.emit({ kind: 'out', x: p.x, z: p.z });
}

function useBall(state, p, ctx) {
  if (p.cooldown > 0) return;
  const i = held(state, p.seat);
  if (i >= 0) {
    const b = state.balls[i];
    const fx = Math.sin(p.yaw);
    const fz = Math.cos(p.yaw);
    const c = Math.cos(p.pitch);
    const s = Math.sin(p.pitch);
    b.held = null;
    b.live = p.seat;
    b.liveFor = LIVE_S;
    b.x = p.x + fx * c * 0.7;
    b.y = EYE + s * 0.7;
    b.z = p.z + fz * c * 0.7;
    b.vx = fx * c * THROW_SPEED + p.vx * 0.3;
    b.vy = s * THROW_SPEED;
    b.vz = fz * c * THROW_SPEED + p.vz * 0.3;
    p.cooldown = COOLDOWN;
    ctx.emit({ kind: 'throw' });
    return;
  }
  let best = -1;
  let bestD = Infinity;
  for (let k = 0; k < state.balls.length; k++) {
    const b = state.balls[k];
    if (b.live === null || b.live === p.seat) continue;
    const dx = b.x - p.x;
    const dz = b.z - p.z;
    const d = Math.hypot(dx, dz);
    if (d <= CATCH_RANGE * p.reach && b.vx * -dx + b.vz * -dz > 0 && d < bestD) {
      bestD = d;
      best = k;
    }
  }
  if (best < 0) return;
  const b = state.balls[best];
  const thrower = b.live;
  b.live = null;
  b.held = p.seat;
  p.cooldown = COOLDOWN;
  ctx.emit({ kind: 'catch', x: p.x, z: p.z });
  knockOut(state, thrower, p.seat, ctx);
}

/** Steers a bot round the crate in its way instead of walking into its face. */
function around(state, me, move) {
  const l = Math.hypot(move.x, move.z);
  if (l < 0.1) return move;
  const ax = me.x + (move.x / l) * 0.8;
  const az = me.z + (move.z / l) * 0.8;
  const b = state.blocks.find((k) => inBlock(k, ax, az, PLAYER_R));
  if (!b) return move;
  const acrossX = Math.abs(me.z - b.z) > b.hz;
  if (acrossX) {
    const side = me.x + move.x >= b.x ? 1 : -1;
    return { x: side * l, z: 0 };
  }
  const side = me.z + move.z >= b.z ? 1 : -1;
  return { x: 0, z: side * l };
}

export default defineGame({
  meta: {
    name: 'Dodgeball',
    players: [2, 8],
    controls: 'move_aim',
    seconds: SECONDS,
    goal: 'Grab a ball and throw it at your rivals',
    win: 'Most hits when the whistle goes wins',
    rules: 'Run over a ball to pick it up, aim with the mouse and press action to throw. A hit knocks someone out for a few seconds. Empty handed, press action as a ball flies at you to catch it and send the thrower off instead. Further throws are lobbed higher.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    const size = crowd(n);
    const hx = HALF_X * size;
    const hz = HALF_Z * size;
    const perEnd = Math.max(2, Math.ceil(n / 2));
    const balls = crowdCount(BALLS, n);
    const blocks = [];
    for (const [sx, sz] of [
      [1, 1],
      [1, -1],
      [-1, 1],
      [-1, -1],
    ])
      blocks.push({ x: 7.5 * sx * size, z: 7 * sz * size, hx: 1.4 * size, hz: 1 * size });
    return {
      size,
      hx,
      hz,
      blocks,
      balls: Array.from({ length: balls }, (_, i) => ({
        id: i,
        x: (i - (balls - 1) / 2) * 3.4,
        y: BALL_R,
        z: 0,
        vx: 0,
        vy: 0,
        vz: 0,
        held: null,
        live: null,
        liveFor: 0,
      })),
      players: ctx.seats.map((s, i) => {
        const end = i % 2 === 0 ? -1 : 1;
        return {
          seat: s.seat,
          end,
          x: (Math.floor(i / 2) - (perEnd - 1) / 2) * 6 * size,
          z: end * (hz - 3.5),
          vx: 0,
          vz: 0,
          yaw: end < 0 ? 0 : Math.PI,
          pitch: 0,
          r: PLAYER_R * s.body.radius,
          mass: s.body.mass,
          speed: s.body.speed,
          reach: 1 + (s.body.radius - 1) * (0.12 / 0.22),
          hits: 0,
          outs: 0,
          outFor: 0,
          cooldown: 0,
          think: 0.2,
          aimFor: 0,
          strafe: 0,
          aimOff: 0,
          grab: -1,
        };
      }),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    for (const p of state.players) {
      const input = ctx.input(p.seat);
      p.cooldown = Math.max(0, p.cooldown - dt);
      if (input.aim) {
        const dx = input.aim.x - p.x;
        const dz = input.aim.z - p.z;
        const d = Math.hypot(dx, dz);
        if (d > 0.3) {
          p.yaw = Math.atan2(dx, dz);
          p.pitch = lobFor(d);
        }
      } else if (Math.hypot(input.move.x, input.move.z) > 0.2) {
        p.yaw = Math.atan2(input.move.x, input.move.z);
        p.pitch = lobFor(14);
      }
      if (p.outFor > 0) {
        p.outFor -= dt;
        if (p.outFor <= 0) {
          p.outFor = 0;
          p.x = 0;
          p.z = p.end * (state.hz - 3);
          p.vx = 0;
          p.vz = 0;
          p.yaw = p.end < 0 ? 0 : Math.PI;
          ctx.emit({ kind: 'back' });
        }
        continue;
      }
      moveBody(p, input.move, dt, state);
      if (held(state, p.seat) < 0) {
        const reach = PICKUP_RANGE * p.reach;
        const b = state.balls.find((q) => q.held === null && q.live === null && Math.hypot(q.x - p.x, q.z - p.z) <= reach && q.y < PLAYER_H);
        if (b) {
          b.held = p.seat;
          ctx.emit({ kind: 'pickup' });
        }
      }
      if (input.pressed('action')) {
        p.grab = Math.round((ctx.time + dt) * 100) / 100;
        useBall(state, p, ctx);
      }
    }

    for (const b of state.balls) {
      if (b.held !== null) {
        const p = find(state, b.held);
        b.x = p.x + Math.sin(p.yaw) * 0.55;
        b.y = EYE - 0.25;
        b.z = p.z + Math.cos(p.yaw) * 0.55;
        b.vx = 0;
        b.vy = 0;
        b.vz = 0;
        continue;
      }
      if (b.live !== null) {
        b.liveFor -= dt;
        if (b.liveFor <= 0) b.live = null;
      }
      b.vy -= GRAVITY * dt;
      b.x += b.vx * dt;
      b.y += b.vy * dt;
      b.z += b.vz * dt;
      if (b.y <= BALL_R) {
        b.y = BALL_R;
        if (b.vy < -0.5) {
          b.vy = -b.vy * BOUNCE;
          ctx.emit({ kind: 'bounce' });
        } else {
          b.vy = 0;
          const keep = Math.exp(-ROLL_DRAG * dt);
          b.vx *= keep;
          b.vz *= keep;
        }
      }
      const bx = state.hx - BALL_R;
      const bz = state.hz - BALL_R;
      if (Math.abs(b.x) > bx) {
        b.x = Math.max(-bx, Math.min(bx, b.x));
        b.vx = -b.vx * BOUNCE;
      }
      if (Math.abs(b.z) > bz) {
        b.z = Math.max(-bz, Math.min(bz, b.z));
        b.vz = -b.vz * BOUNCE;
      }
    }

    const knocked = [];
    for (const b of state.balls) {
      if (b.live === null) continue;
      for (const p of state.players) {
        if (p.seat === b.live || p.outFor > 0) continue;
        const reach = BALL_R + p.r;
        if (Math.hypot(b.x - p.x, b.z - p.z) <= reach && b.y >= -BALL_R && b.y <= PLAYER_H + BALL_R) {
          knocked.push([p.seat, b.live]);
          b.live = null;
          b.vx *= 0.1;
          b.vz *= 0.1;
          b.vy = 0;
          break;
        }
      }
    }
    for (const [seat, by] of knocked) knockOut(state, seat, by, ctx);

    if (ctx.time + dt >= SECONDS) {
      const rows = state.players.slice().sort((a, b) => b.hits - a.hits || a.outs - b.outs);
      const groups = [];
      let last = null;
      for (const p of rows) {
        const key = `${p.hits}:${p.outs}`;
        if (groups.length && key === last) groups[groups.length - 1].push(p.seat);
        else groups.push([p.seat]);
        last = key;
      }
      ctx.end(groups);
    }
  },

  bot(state, seat, ctx) {
    const me = find(state, seat);
    const skill = ctx.skill(seat);
    const dt = ctx.dt;
    me.think -= dt;
    if (me.think <= 0) {
      me.think = between(ctx.rand, 0.3, 0.8);
      me.strafe = [-1, 0, 1][Math.floor(ctx.rand() * 3)];
      const w = aimError(skill) * 0.6;
      me.aimOff = between(ctx.rand, -w, w);
    }
    if (me.outFor > 0) return {};
    const holding = held(state, seat) >= 0;
    let dodging = null;
    for (const b of state.balls) {
      if (b.live === null || b.live === seat) continue;
      const dx = me.x - b.x;
      const dz = me.z - b.z;
      const d = Math.max(0.01, Math.hypot(dx, dz));
      if ((b.vx * dx + b.vz * dz) / d > 2 && (dodging === null || d < dodging)) dodging = d;
    }
    let target = null;
    let near = Infinity;
    for (const p of state.players) {
      if (p.seat === seat || p.outFor > 0) continue;
      const d = Math.hypot(p.x - me.x, p.z - me.z);
      if (d < near) {
        near = d;
        target = p;
      }
    }
    let move = { x: 0, z: 0 };
    let yaw = me.yaw;
    let fire = false;
    let aimDist = 14;
    if (holding && target) {
      const dx = target.x - me.x;
      const dz = target.z - me.z;
      const d = Math.max(0.01, Math.hypot(dx, dz));
      const want = Math.atan2(dx, dz) + me.aimOff;
      yaw = me.yaw + wrap(want - me.yaw) * Math.min(1, 7 * dt);
      aimDist = d;
      // Lined up on the mark, give or take the error a shaky bot means to throw with.
      me.aimFor = Math.abs(wrap(Math.atan2(dx, dz) - yaw)) < Math.acos(0.99) + Math.abs(me.aimOff) ? me.aimFor + dt : Math.max(0, me.aimFor - dt);
      if (me.aimFor > AIM_DELAY + reaction(skill) * 0.6 && d < 26 * state.size) {
        fire = ctx.rand() >= hesitation(skill);
        me.aimFor = 0;
      }
      // Hold the line rather than charging into the throw: strafe across the aim, close in only from far off.
      const fx = Math.sin(yaw);
      const fz = Math.cos(yaw);
      const forward = d > 14 * state.size ? 0.5 : 0;
      move = { x: fx * forward + fz * me.strafe * 0.7, z: fz * forward - fx * me.strafe * 0.7 };
    } else if (!holding) {
      let ball = null;
      let bd = Infinity;
      for (const b of state.balls) {
        if (b.held !== null || b.live !== null) continue;
        const d = Math.hypot(b.x - me.x, b.z - me.z);
        if (d < bd) {
          bd = d;
          ball = b;
        }
      }
      if (ball) {
        yaw = me.yaw + wrap(Math.atan2(ball.x - me.x, ball.z - me.z) - me.yaw) * Math.min(1, 8 * dt);
        move = { x: Math.sin(yaw), z: Math.cos(yaw) };
      }
    }
    if (dodging !== null && dodging < 7) {
      const side = me.strafe >= 0 ? 1 : -1;
      move = { x: Math.cos(yaw) * side, z: -Math.sin(yaw) * side };
      const odds = 0.01 + Math.pow(skill, 5) * 0.1;
      if (!holding && dodging < CATCH_RANGE * 0.8 && ctx.rand() < odds) fire = true;
    }
    move = around(state, me, move);
    const ml = Math.hypot(move.x, move.z);
    if (ml > 1) move = { x: move.x / ml, z: move.z / ml };
    return { move, aim: { x: me.x + Math.sin(yaw) * aimDist, z: me.z + Math.cos(yaw) * aimDist }, action: fire };
  },

  view(state, v) {
    v.ground('wood');
    v.camera.frame(state.hx + 1, state.hz + 1, 62);
    v.box('court', 0, 0, state.hx * 2, state.hz * 2, { h: 0.1, y: -0.1, color: 'wood' });
    v.box('line', 0, 0, state.hx * 2, 0.15, { h: 0.02, color: 'light' });
    v.box('endN', 0, -state.hz - 0.3, state.hx * 2 + 1.2, 0.6, { h: 1.6, color: 'blue' });
    v.box('endS', 0, state.hz + 0.3, state.hx * 2 + 1.2, 0.6, { h: 0.5, color: 'blue' });
    v.box('sideW', -state.hx - 0.3, 0, 0.6, state.hz * 2, { h: 0.9, color: 'blue' });
    v.box('sideE', state.hx + 0.3, 0, 0.6, state.hz * 2, { h: 0.9, color: 'blue' });
    state.blocks.forEach((b, i) => v.box(`crate${i}`, b.x, b.z, b.hx * 2, b.hz * 2, { h: 1, color: 'orange' }));
    for (const b of state.balls) {
      v.ball(`ball${b.id}`, b.x, b.z, BALL_R, { y: b.y - BALL_R, color: b.live !== null ? 'red' : 'pink', spin: b.x + b.z });
    }
    for (const p of state.players) {
      v.player(p.seat, p, { yaw: p.yaw, pose: p.outFor > 0 ? 'sad' : v.time - p.grab < 0.3 ? 'cheer' : held(state, p.seat) >= 0 ? 'play' : 'idle', hidden: p.outFor > 0 && p.outFor < OUT_S - 1.2 });
    }
    v.hud({
      objective: 'Grab a ball, aim and throw. Catch one to knock the thrower out.',
      alert: null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({ seat: p.seat, score: p.hits, label: p.outFor > 0 ? `back in ${Math.ceil(p.outFor)}` : null })),
    });
  },

  effect(e, v) {
    if (e.kind === 'out') {
      v.sound('hit');
      v.burst(e.x, e.z, 'red');
    } else if (e.kind === 'catch') v.sound('confirm');
    else if (e.kind === 'throw') v.sound('bump');
    else if (e.kind === 'pickup') v.sound('tick');
    else if (e.kind === 'back') v.sound('bell');
  },
});
