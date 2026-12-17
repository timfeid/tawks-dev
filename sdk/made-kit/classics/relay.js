import { defineGame } from '@tawks/made-kit';

const HALF_X = 5;
const END_Z = 19;
const PEN_Z = END_Z - 1.6;
const PEN_R = 1.4;
const PASS_RANGE = 1.5;
const GATES = [
  [-8.5, 0],
  [0, 2.2],
  [8.5, 4.4],
];
const GATE_GAP = 3.4;
const GATE_THICK = 0.6;
const GATE_SWAY = 2.9;
const GATE_RATE = 1.1;
const FIRST_FUSE = 15;
const FIRST_FUSE_TWO = 30;
const FUSE_SHRINK = 0.78;
const MIN_FUSE = 6;
const FUSE_JITTER = 0.12;
const RELIGHT_S = 2;
const BENCH_X = HALF_X + 2.5;
const BENCH_ROOM = 1.2;
const RUN = 8.5;
const START_Z = PEN_Z - 2.5;
const RUNNER_R = 0.55;
const ACCEL = 55;
const FRICTION = 9;

const pace = (s) => 0.62 + s * 0.38;
const round2 = (n) => Math.round(n * 100) / 100;
const firstFuse = (n) => (n <= 2 ? FIRST_FUSE_TWO : FIRST_FUSE);
const roundFuse = (n, round) => Math.max(MIN_FUSE, firstFuse(n) * Math.pow(FUSE_SHRINK, Math.max(0, round - 1)));
const gateX = (gate, t) => GATE_SWAY * Math.sin(t * GATE_RATE + GATES[gate][1]);

function run(p, stick, dt) {
  const speed = RUN * p.speed;
  const l = Math.hypot(stick.x, stick.z);
  const push = Math.min(1, l);
  if (push > 1e-3) {
    const wx = stick.x / l;
    const wz = stick.z / l;
    const add = Math.max(0, speed * push - (p.vx * wx + p.vz * wz));
    const step = Math.min(ACCEL * p.speed * dt, add);
    p.vx += wx * step;
    p.vz += wz * step;
    p.yaw = Math.atan2(wx, wz);
  }
  const moving = Math.hypot(p.vx, p.vz);
  if (moving > 0) {
    const drop = moving * FRICTION * dt * Math.min(1.2, Math.max(0.7, 2 - p.mass)) * (push > 0.1 ? 0.35 : 1);
    const keep = Math.max(0, moving - drop) / moving;
    p.vx *= keep;
    p.vz *= keep;
  }
  p.x += p.vx * dt;
  p.z += p.vz * dt;
}

function steerTo(from, x, z) {
  const dx = x - from.x;
  const dz = z - from.z;
  const l = Math.hypot(dx, dz);
  return l < 1e-3 ? { x: 0, z: 0 } : { x: dx / l, z: dz / l };
}

function keepNear(p, x, z, r) {
  const dx = p.x - x;
  const dz = p.z - z;
  const d = Math.hypot(dx, dz);
  if (d <= r) return;
  p.x = x + (dx / d) * r;
  p.z = z + (dz / d) * r;
  p.vx *= 0.2;
  p.vz *= 0.2;
}

function passGates(p, beforeZ, t) {
  const band = GATE_THICK / 2 + RUNNER_R;
  const open = GATE_GAP / 2 - RUNNER_R;
  for (let g = 0; g < GATES.length; g++) {
    const gz = GATES[g][0];
    if (Math.abs(p.z - gz) >= band) continue;
    const gap = gateX(g, t);
    if (Math.abs(p.x - gap) <= open) continue;
    if (Math.abs(beforeZ - gz) < band) {
      p.x = Math.min(gap + open, Math.max(gap - open, p.x));
      p.vx = 0;
    } else {
      p.z = gz + (beforeZ < gz ? -1 : 1) * band;
      p.vz = 0;
    }
  }
}

const pen = (state) => ({ x: 0, z: state.heading * PEN_Z });
const find = (state, seat) => state.players.find((p) => p.seat === seat);
const stillIn = (state) => state.players.filter((p) => p.out === null).map((p) => p.seat);

function benchSpot(state, p) {
  const n = state.players.length;
  const i = state.players.indexOf(p);
  return { x: (p.out === null ? 1 : -1) * BENCH_X, z: (i - (n - 1) / 2) * 3 };
}

function bench(state, p) {
  const spot = benchSpot(state, p);
  p.x = spot.x;
  p.z = spot.z;
  p.vx = 0;
  p.vz = 0;
}

function nextAfter(state, seat) {
  const left = stillIn(state);
  const at = state.players.findIndex((p) => p.seat === seat);
  for (let step = 1; step < state.players.length; step++) {
    const other = state.players[(at + step) % state.players.length].seat;
    if (left.includes(other)) return other;
  }
  return null;
}

function callUp(state, from) {
  state.receiver = nextAfter(state, from);
  const r = state.receiver === null ? null : find(state, state.receiver);
  if (r) {
    const at = pen(state);
    r.x = at.x;
    r.z = at.z;
    r.vx = 0;
    r.vz = 0;
  }
}

function light(state, seat, ctx) {
  if (stillIn(state).length < 2) return;
  state.round += 1;
  state.heading = state.round % 2 === 1 ? 1 : -1;
  const jitter = (ctx.rand() * 2 - 1) * FUSE_JITTER;
  state.fuse = roundFuse(state.players.length, state.round) * (1 + jitter);
  state.lit = state.fuse;
  for (const p of state.players) bench(state, p);
  const h = find(state, seat);
  h.x = 0;
  h.z = -state.heading * START_Z;
  state.holder = seat;
  callUp(state, seat);
  if (ctx.emit) ctx.emit({ kind: 'light' });
}

function carryLine(state, me, skill, t) {
  const band = GATE_THICK / 2 + RUNNER_R;
  let gate = -1;
  let best = Infinity;
  for (let g = 0; g < GATES.length; g++) {
    const ahead = (GATES[g][0] - me.z) * state.heading;
    if (ahead > -band && ahead < best) {
      best = ahead;
      gate = g;
    }
  }
  if (gate < 0) return pen(state);
  const gz = GATES[gate][0];
  const toGo = (gz - me.z) * state.heading;
  const open = GATE_GAP / 2 - RUNNER_R;
  const now = gateX(gate, t);
  if (toGo < 2.5) {
    if (Math.abs(me.x - now) < open - 0.2 || toGo < 0) return { x: now, z: gz + state.heading * 3 };
    return { x: now, z: me.z };
  }
  return { x: gateX(gate, t + (toGo / RUN) * skill), z: gz };
}

export default defineGame({
  meta: {
    name: 'Bomb Relay',
    players: [2, 8],
    controls: 'move',
    seconds: 105,
    goal: 'Run the bomb through the gates and hand it to the next runner',
    win: 'The last runner left wins',
    lose: 'Hold the bomb when the fuse runs out and you are out',
    rules: 'Carry the lit bomb down the lane through the gaps in the sliding gates, then touch the runner waiting in the far pen to hand it on. They run it back the other way. Each new bomb burns shorter than the last.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    let limit = 0;
    for (let round = 1; round < n; round++) limit += roundFuse(n, round) * (1 + FUSE_JITTER) + RELIGHT_S;
    const state = {
      limit: Math.max(RELIGHT_S, Math.ceil(limit)),
      holder: null,
      receiver: null,
      heading: 1,
      fuse: 0,
      lit: 0,
      round: 0,
      relight: 0,
      after: null,
      players: ctx.seats.map((s) => ({
        seat: s.seat,
        x: 0,
        z: 0,
        vx: 0,
        vz: 0,
        yaw: 0,
        r: RUNNER_R * s.body.radius,
        mass: s.body.mass,
        speed: s.body.speed,
        out: null,
        passes: 0,
      })),
    };
    for (const p of state.players) bench(state, p);
    const first = state.players[Math.floor(ctx.rand() * n)].seat;
    light(state, first, ctx);
    return state;
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    const now = ctx.time + dt;
    for (const p of state.players) {
      const before = p.z;
      run(p, ctx.input(p.seat).move, dt);
      if (p.seat === state.holder) {
        passGates(p, before, now);
        const ex = HALF_X - RUNNER_R;
        const ez = END_Z - RUNNER_R;
        if (Math.abs(p.x) > ex) {
          p.x = Math.max(-ex, Math.min(ex, p.x));
          p.vx = 0;
        }
        if (Math.abs(p.z) > ez) {
          p.z = Math.max(-ez, Math.min(ez, p.z));
          p.vz = 0;
        }
      } else if (p.seat === state.receiver) {
        const at = pen(state);
        keepNear(p, at.x, at.z, PEN_R);
      } else {
        const spot = benchSpot(state, p);
        keepNear(p, spot.x, spot.z, BENCH_ROOM);
      }
    }

    if (state.holder !== null) {
      const from = find(state, state.holder);
      const to = state.receiver === null ? null : find(state, state.receiver);
      if (to && Math.hypot(from.x - to.x, from.z - to.z) <= PASS_RANGE + RUNNER_R) {
        from.passes += 1;
        state.holder = to.seat;
        state.heading = -state.heading;
        bench(state, from);
        callUp(state, to.seat);
        ctx.emit({ kind: 'pass', x: to.x, z: to.z });
      }
      state.fuse -= dt;
      if (state.fuse <= 0) {
        const due = state.receiver;
        const h = find(state, state.holder);
        h.out = now;
        ctx.emit({ kind: 'boom', x: h.x, z: h.z });
        state.holder = null;
        state.receiver = null;
        for (const p of state.players) bench(state, p);
        state.relight = RELIGHT_S;
        state.after = due;
      }
    } else if (state.relight > 0) {
      state.relight -= dt;
      if (state.relight <= 0) {
        const after = state.after;
        state.after = null;
        const ok = after !== null && find(state, after).out === null;
        const start = ok ? after : stillIn(state)[0];
        if (start !== undefined) light(state, start, ctx);
      }
    }

    if (stillIn(state).length <= 1 || now >= state.limit) {
      const order = state.players.map((p) => ({ seat: p.seat, at: p.out === null ? Infinity : p.out })).sort((a, b) => b.at - a.at);
      const groups = [];
      let last = null;
      for (const o of order) {
        if (groups.length && (o.at === last || Math.abs(o.at - last) < 1e-3)) groups[groups.length - 1].push(o.seat);
        else groups.push([o.seat]);
        last = o.at;
      }
      ctx.end(groups);
    }
  },

  bot(state, seat, ctx) {
    const me = find(state, seat);
    const skill = ctx.skill(seat);
    if (state.holder === seat) {
      const line = carryLine(state, me, skill, ctx.time);
      const toward = steerTo(me, line.x, line.z);
      const wobble = (1 - skill) * 0.35;
      return { move: { x: (toward.x + (ctx.rand() * 2 - 1) * wobble) * pace(skill), z: toward.z * pace(skill) } };
    }
    if (state.receiver === seat) {
      const at = pen(state);
      // Waiting in the pen, a bot steps to and fro on the side the bomb comes from.
      const sway = Math.sin(ctx.time * 1.4 + seat) * (PEN_R - 0.2);
      const to = { x: at.x + sway, z: at.z - state.heading * 0.6 };
      return Math.hypot(me.x - to.x, me.z - to.z) > 0.2 ? { move: steerTo(me, to.x, to.z) } : {};
    }
    // Runners waiting their turn pace about on the bench.
    const spot = benchSpot(state, me);
    const a = ctx.time * 0.9 + seat * 1.3;
    const to = { x: spot.x + Math.sin(a) * 1.1, z: spot.z + Math.cos(a) * 1.1 };
    const step = steerTo(me, to.x, to.z);
    return Math.hypot(me.x - to.x, me.z - to.z) > 0.2 ? { move: { x: step.x * 0.5, z: step.z * 0.5 } } : {};
  },

  view(state, v) {
    const now = v.time;
    v.ground('grass');
    v.camera.frame(BENCH_X + 2.5, END_Z + 1.5, 62);
    v.box('lane', 0, 0, HALF_X * 2, END_Z * 2, { h: 0.1, y: -0.1, color: 'sand' });
    v.box('railL', -HALF_X - 0.2, 0, 0.4, END_Z * 2 + 0.4, { h: 0.5, color: 'orange' });
    v.box('railR', HALF_X + 0.2, 0, 0.4, END_Z * 2 + 0.4, { h: 0.5, color: 'orange' });
    v.box('endN', 0, -END_Z - 0.2, HALF_X * 2 + 0.8, 0.4, { h: 0.5, color: 'orange' });
    v.box('endS', 0, END_Z + 0.2, HALF_X * 2 + 0.8, 0.4, { h: 0.5, color: 'orange' });
    v.box('benchIn', BENCH_X, 0, 2.8, state.players.length * 3 + 1, { h: 0.08, y: -0.08, color: 'green' });
    v.box('benchOut', -BENCH_X, 0, 2.8, state.players.length * 3 + 1, { h: 0.08, y: -0.08, color: 'stone' });
    for (let g = 0; g < GATES.length; g++) {
      const gz = GATES[g][0];
      const gap = gateX(g, now);
      const left = gap - GATE_GAP / 2 + HALF_X;
      const right = HALF_X - (gap + GATE_GAP / 2);
      if (left > 0.05) v.box(`gate${g}l`, -HALF_X + left / 2, gz, left, GATE_THICK, { h: 1.2, color: 'dark' });
      if (right > 0.05) v.box(`gate${g}r`, HALF_X - right / 2, gz, right, GATE_THICK, { h: 1.2, color: 'dark' });
    }
    const target = state.receiver !== null ? pen(state) : null;
    if (target) v.marker('pen', target.x, target.z, PEN_R + 0.4, { color: 'gold' });
    for (const p of state.players) {
      const pose = p.out !== null ? 'sad' : p.seat === state.holder ? 'ride' : p.seat === state.receiver ? 'wave' : 'sit';
      v.player(p.seat, p, { pose });
    }
    const holder = state.holder === null ? null : find(state, state.holder);
    if (holder) {
      const hot = state.fuse < 3;
      v.ball('bomb', holder.x, holder.z, 0.42, { y: 1.7, color: 'dark', spin: now * 4 });
      v.ball('spark', holder.x, holder.z, hot ? 0.2 : 0.14, { y: 2.55, color: hot ? 'red' : 'orange' });
    }
    v.hud({
      objective: 'Carry the bomb through the gates to the lit pen.',
      alert: holder && state.fuse < 3 ? 'The fuse is almost out' : !holder && state.relight > 0 ? 'Next bomb coming' : null,
      timer: Math.max(0, state.limit - now),
      meter: holder && state.lit > 0 ? { label: `Fuse ${Math.max(0, state.fuse).toFixed(1)} s`, value: Math.max(0, state.fuse / state.lit), color: state.fuse < 3 ? 'red' : 'orange' } : null,
      scores: state.players.map((p) => ({ seat: p.seat, up: p.out === null, score: p.passes, label: p.seat === state.holder ? 'has the bomb' : null })),
    });
  },

  effect(e, v) {
    if (e.kind === 'boom') {
      v.sound('lose');
      v.burst(e.x, e.z, 'orange');
    } else if (e.kind === 'pass') v.sound('confirm');
    else if (e.kind === 'light') v.sound('tick');
  },
});
