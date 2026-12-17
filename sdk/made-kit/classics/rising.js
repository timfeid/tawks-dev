import { defineGame } from '@tawks/made-kit';

const ARENA_R = 9.5;
const PAD_R = 1.7;
const STEP = 1.5;
const LEVELS = 16;
const PADS_PER_LEVEL = 4;
const GRAVITY = 30;
const JUMP = 11.5;
const CRUMBLE_S = 0.9;
const REGROW_S = 5;
const WADE = 0.5;
const SECONDS = 90;
const WATER_START = -2;
const WATER_SPEED = 0.2;
const WATER_ACCEL = 0.0022;
const PLAYER_H = 1;
const RUN = 8.5;
const RUNNER_R = 0.55;
const ACCEL = 55;
const FRICTION = 9;
const AIR = -2;
const FLOOR = -1;

const crowd = (n) => Math.sqrt(Math.max(4, n) / 4);
const crowdCount = (base, n) => Math.ceil((base * Math.max(4, n)) / 4);
const reaction = (s) => 0.12 + (1 - s) * 0.85;
const pace = (s) => 0.62 + s * 0.38;
const round2 = (n) => Math.round(n * 100) / 100;
const waterAt = (t) => WATER_START + WATER_SPEED * t + WATER_ACCEL * t * t;
const padY = (state, i) => (Math.floor(i / state.per) + 1) * STEP;
const width = (p) => 1 + (p.size - 1) / 0.22;

function padState(state, i, now) {
  const s = state.pads[i];
  if (s === 0) return 'solid';
  if (s > 0) return now < s ? 'crumbling' : 'gone';
  return 'gone';
}
const standable = (state, i, now) => padState(state, i, now) !== 'gone';

function under(state, i, x, z, p) {
  return Math.hypot(state.px[i] - x, state.pz[i] - z) <= PAD_R + (p.size - 1) * 0.8;
}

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

function holdInside(p, radius) {
  const d = Math.hypot(p.x, p.z);
  const edge = radius - p.r;
  if (d > edge && d > 1e-4) {
    p.x = (p.x / d) * edge;
    p.z = (p.z / d) * edge;
    p.vx *= 0.2;
    p.vz *= 0.2;
  }
}

function steerTo(from, x, z) {
  const dx = x - from.x;
  const dz = z - from.z;
  const l = Math.hypot(dx, dz);
  return l < 1e-3 ? { x: 0, z: 0 } : { x: dx / l, z: dz / l };
}

function landing(state, p, from, to, now) {
  let best = -1;
  for (let i = 0; i < state.pads.length; i++) {
    const y = padY(state, i);
    if (y > from + 0.05 || y < to || !standable(state, i, now) || !under(state, i, p.x, p.z, p)) continue;
    if (best < 0 || y > padY(state, best)) best = i;
  }
  return best;
}

function nextPad(state, me, now) {
  const here = me.footing >= 0 ? me.footing : -1;
  const pick = (rise, reach) => {
    let best = -1;
    let bestD = Infinity;
    for (let i = 0; i < state.pads.length; i++) {
      if (i === here || state.pads[i] !== 0 || Math.abs(padY(state, i) - (me.y + rise)) >= 0.3) continue;
      const d = Math.hypot(state.px[i] - me.x, state.pz[i] - me.z);
      if (d <= reach && d < bestD) {
        bestD = d;
        best = i;
      }
    }
    return best;
  };
  const reach = PAD_R * 2 + 3.2;
  let i = pick(STEP, reach);
  if (i < 0) i = pick(0, reach);
  if (i < 0) i = pick(STEP, Infinity);
  return i;
}

function catchPad(state, me, now) {
  let best = -1;
  for (let i = 0; i < state.pads.length; i++) {
    const y = padY(state, i);
    if (!standable(state, i, now) || y >= me.y - 0.05 || y <= state.water) continue;
    if (Math.hypot(state.px[i] - me.x, state.pz[i] - me.z) > PAD_R + 3) continue;
    if (best < 0 || y > padY(state, best)) best = i;
  }
  return best;
}

export default defineGame({
  meta: {
    name: 'Rising Water',
    players: [2, 8],
    controls: 'move_action',
    seconds: SECONDS,
    goal: 'Jump up the platforms to stay above the rising water',
    win: 'The last one above the water wins',
    lose: 'Let the water reach you and you are out',
    rules: 'The arena floods from the bottom while a spiral of floating platforms climbs out of it. Press action to jump. Every platform gives way a moment after someone lands on it, so keep climbing. Small builds jump higher; broad builds wear platforms out faster.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    const size = crowd(n);
    const per = crowdCount(PADS_PER_LEVEL, n);
    const radius = ARENA_R * size;
    const px = [];
    const pz = [];
    for (let level = 1; level <= LEVELS; level++) {
      const turn = level * 0.5 + (ctx.rand() * 0.3 - 0.15);
      for (let i = 0; i < per; i++) {
        const a = turn + (i * Math.PI * 2) / per;
        const out = (3.5 + ctx.rand() * 2.5) * size;
        px.push(round2(Math.cos(a) * out));
        pz.push(round2(Math.sin(a) * out));
      }
    }
    return {
      radius,
      per,
      water: waterAt(0),
      cam: 0,
      px,
      pz,
      pads: px.map(() => 0),
      players: ctx.seats.map((s, i) => {
        const a = (Math.PI * 2 * i) / n + 0.5;
        return {
          seat: s.seat,
          x: Math.cos(a) * radius * 0.6,
          z: Math.sin(a) * radius * 0.6,
          vx: 0,
          vz: 0,
          yaw: 0,
          y: 0,
          vy: 0,
          r: RUNNER_R * s.body.radius,
          size: s.body.radius,
          mass: s.body.mass,
          speed: s.body.speed,
          footing: FLOOR,
          out: null,
          react: null,
          falling: null,
          aim: -1,
          landed: 0,
        };
      }),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    const now = ctx.time + dt;
    state.water = waterAt(now);
    for (const p of state.players) {
      if (p.out !== null) {
        p.y -= 3 * dt;
        continue;
      }
      const input = ctx.input(p.seat);
      const was = p.footing;
      run(p, input.move, dt);
      holdInside(p, state.radius);
      if (p.footing >= 0 && !(standable(state, p.footing, now) && under(state, p.footing, p.x, p.z, p))) p.footing = AIR;
      if ((input.pressed('action') || input.held('action')) && p.footing !== AIR) {
        p.footing = AIR;
        p.vy = JUMP * (1 - (width(p) - 1) * 0.12);
      }
      if (p.footing === AIR) {
        p.vy -= GRAVITY * dt;
        const next = p.y + p.vy * dt;
        const caught = p.vy <= 0 ? landing(state, p, p.y, next, now) : -1;
        if (caught >= 0) {
          p.y = padY(state, caught);
          p.vy = 0;
          p.footing = caught;
          p.landed = round2(now);
        } else if (next <= 0) {
          p.y = 0;
          p.vy = 0;
          p.footing = FLOOR;
          p.landed = round2(now);
        } else p.y = next;
      }
      if (was !== AIR && p.footing === AIR && p.vy > 0) ctx.emit({ kind: 'jump' });
    }

    const ps = state.players;
    for (let i = 0; i < ps.length; i++) {
      for (let j = i + 1; j < ps.length; j++) {
        const a = ps[i];
        const b = ps[j];
        if (a.out !== null || b.out !== null || Math.abs(a.y - b.y) > PLAYER_H) continue;
        const reach = RUNNER_R * (a.size + b.size);
        const dx = b.x - a.x;
        const dz = b.z - a.z;
        const d = Math.hypot(dx, dz);
        if (d >= reach || d < 1e-4) continue;
        const push = reach - d;
        const as = b.mass / (a.mass + b.mass);
        const bs = a.mass / (a.mass + b.mass);
        a.x -= (dx / d) * push * as;
        a.z -= (dz / d) * push * as;
        b.x += (dx / d) * push * bs;
        b.z += (dz / d) * push * bs;
      }
    }
    for (const p of ps) if (p.out === null) holdInside(p, state.radius);

    for (const p of ps) {
      if (p.out !== null || p.footing < 0) continue;
      const ends = round2(now + CRUMBLE_S / Math.sqrt(p.mass));
      const s = padState(state, p.footing, now);
      if (s === 'solid') {
        state.pads[p.footing] = ends;
        ctx.emit({ kind: 'crack', x: state.px[p.footing], z: state.pz[p.footing] });
      } else if (s === 'crumbling') state.pads[p.footing] = Math.min(state.pads[p.footing], ends);
    }
    for (let i = 0; i < state.pads.length; i++) {
      const s = state.pads[i];
      if (s > 0 && now >= s) {
        state.pads[i] = -round2(now + REGROW_S);
        ctx.emit({ kind: 'crumble', x: state.px[i], z: state.pz[i] });
      } else if (s < 0 && now >= -s && padY(state, i) > state.water + WADE) state.pads[i] = 0;
    }

    for (const p of ps) {
      if (p.out === null && state.water > p.y + WADE) {
        p.out = now;
        p.vx = 0;
        p.vz = 0;
        p.vy = 0;
        ctx.emit({ kind: 'dunked', x: p.x, z: p.z });
      }
    }

    const alive = ps.filter((p) => p.out === null);
    const mean = alive.length ? alive.reduce((sum, p) => sum + p.y, 0) / alive.length : state.cam;
    const want = Math.max(0, Math.max(state.water, mean - 1));
    state.cam = round2(state.cam + (want - state.cam) * Math.min(1, dt * 1.5));

    const up = alive.length;
    if (up === 0 || (up === 1 && ps.length > 1) || now >= SECONDS) {
      const order = ps.map((p) => ({ seat: p.seat, at: p.out === null ? SECONDS * 10 + p.y : p.out })).sort((a, b) => b.at - a.at);
      const groups = [];
      let last = null;
      for (const o of order) {
        if (groups.length && Math.abs(o.at - last) < 1e-3) groups[groups.length - 1].push(o.seat);
        else groups.push([o.seat]);
        last = o.at;
      }
      ctx.end(groups);
    }
  },

  bot(state, seat, ctx) {
    const me = state.players.find((p) => p.seat === seat);
    if (me.out !== null) return {};
    const skill = ctx.skill(seat);
    const now = ctx.time;
    if (me.footing === AIR) {
      let aim = me.aim;
      if (aim >= 0 && !(standable(state, aim, now) && (me.vy > 0 || padY(state, aim) <= me.y + 0.05))) aim = -1;
      if (aim < 0) {
        if (me.falling === null) me.falling = reaction(skill) * 0.6;
        me.falling -= ctx.dt;
        if (me.falling <= 0) aim = catchPad(state, me, now);
      }
      if (aim < 0) return {};
      me.aim = aim;
      const away = Math.hypot(state.px[aim] - me.x, state.pz[aim] - me.z);
      const stick = steerTo(me, state.px[aim], state.pz[aim]);
      const ease = Math.min(1, away / 1.2) * pace(skill);
      return { move: { x: stick.x * ease, z: stick.z * ease } };
    }
    me.falling = null;
    if (me.react === null) me.react = reaction(skill) * 0.5;
    me.react -= ctx.dt;
    if (me.react > 0) return {};
    const target = nextPad(state, me, now);
    if (target < 0) return {};
    me.aim = target;
    const away = Math.hypot(state.px[target] - me.x, state.pz[target] - me.z);
    const wobble = (1 - skill) * 1.4;
    const lead = PAD_R + 1.8 + (ctx.rand() * 2 - 1) * wobble;
    const jump = away <= Math.max(0.5, lead) || (padY(state, target) > me.y + 0.3 && away < PAD_R);
    if (jump) me.react = null;
    const stick = steerTo(me, state.px[target], state.pz[target]);
    return { move: { x: stick.x * pace(skill), z: stick.z * pace(skill) }, action: jump };
  },

  view(state, v) {
    const now = v.time;
    // The camera always looks at height 0, so the whole tank is drawn shifted down as everyone climbs.
    const lift = state.cam;
    const alive = state.players.filter((p) => p.out === null);
    const top = Math.max(0, ...alive.map((p) => p.y));
    const low = alive.length ? Math.min(...alive.map((p) => p.y)) : 0;
    v.camera.frame(state.radius + 2 + (top - low) * 0.35, state.radius + 2 + (top - low) * 0.35, 50);
    v.disc('floor', 0, 0, state.radius + 0.6, { color: 'stone', y: -0.6 - lift, height: 0.6 });
    if (state.water > -0.6) v.disc('water', 0, 0, state.radius, { color: 'water', y: -0.7 - lift, height: state.water + 0.7 });
    for (let i = 0; i < state.pads.length; i++) {
      const y = padY(state, i);
      const s = padState(state, i, now);
      if (s === 'gone' || y < state.water - 0.3 || y > top + STEP * 4) continue;
      // The renderer stands a player on any disc above their feet, so a pad over someone is drawn as a ring.
      const under = alive.filter((p) => p.y < y - 0.05 && Math.hypot(state.px[i] - p.x, state.pz[i] - p.z) <= PAD_R + p.r);
      if (under.some((p) => y - p.y > STEP + 0.3)) continue;
      if (under.length) v.marker(`pad${i}`, state.px[i], state.pz[i], PAD_R, { y: y - lift, color: s === 'solid' ? 'yellow' : 'orange' });
      else v.disc(`pad${i}`, state.px[i], state.pz[i], PAD_R, { y: y - 0.35 - lift, height: 0.35, color: s === 'solid' ? 'sand' : 'orange' });
    }
    for (const p of state.players) {
      v.player(p.seat, p, { y: p.y - lift, pose: p.out !== null ? 'sad' : p.footing === AIR ? 'ride' : now - p.landed < 0.25 ? 'sit' : 'idle', hidden: p.out !== null && now - p.out > 1.2 });
    }
    const wet = alive.some((p) => state.water > p.y - 0.6);
    v.hud({
      objective: 'Jump up the platforms. Stay above the water.',
      alert: now < 4 ? 'Press action to jump' : wet ? 'The water is at your feet' : null,
      timer: Math.max(0, SECONDS - now),
      scores: state.players.map((p) => ({ seat: p.seat, up: p.out === null, label: p.out === null ? `height ${Math.round(p.y / STEP)}` : null })),
    });
  },

  effect(e, v) {
    if (e.kind === 'jump') v.sound('pop');
    else if (e.kind === 'crack') v.sound('crack');
    else if (e.kind === 'crumble') {
      v.sound('thud');
      v.burst(e.x, e.z, 'sand');
    } else if (e.kind === 'dunked') {
      v.sound('splash');
      v.burst(e.x, e.z, 'water');
    }
  },
});
