import { defineGame } from '@tawks/made-kit';

const HALL_HALF = 13;
const SECONDS = 60;
const RANGE = 9;
const CONE = 0.42;
const EDGE = 0.25;
const FAR = 0.4;
const SPIN_UP = 0.45;
const HOLD = 0.35;
const CATCH_S = 1;
const BIG_S = 1.5;
const SLIP = 1.2;
const SMALL_GHOSTS = 5;
const POINTS = { small: 1, gold: 3, big: 4 };
const SPEED = { small: 3, gold: 6, big: 1.9 };
const RADIUS = { small: 0.45, gold: 0.4, big: 0.95 };
const GOLD_LIFE = 14;
const PHASE_S = 1;
const LOW = 0.8;
const HIGH = 2.8;
const PLAYER_R = 0.45;
const MAX_SPEED = 7;
const ACCEL = 60;
const FRICTION = 8;

const crowd = (n) => Math.sqrt(Math.max(4, n) / 4);
const crowdCount = (base, n) => Math.ceil((base * Math.max(4, n)) / 4);
const reaction = (s) => 0.12 + (1 - s) * 0.85;
const aimError = (s) => 0.03 + (1 - s) * 0.42;
const hesitation = (s) => (1 - s) * 0.55;
const pace = (s) => 0.62 + s * 0.38;
const tracking = (s) => 2 + s * 6;
const between = (rand, lo, hi) => lo + rand() * (hi - lo);
const round2 = (n) => Math.round(n * 100) / 100;
const wrap = (a) => {
  const t = Math.PI * 2;
  return ((((a + Math.PI) % t) + t) % t) - Math.PI;
};
const progress = (g) => (g.kind === 'big' ? g.together : Math.max(0, ...Object.values(g.drawn)));

function hall(size) {
  const blocks = [];
  for (const [sx, sz] of [
    [1, 1],
    [1, -1],
    [-1, 1],
    [-1, -1],
  ])
    blocks.push({ x: 6 * sx * size, z: 6 * sz * size, hx: 0.7 * size, hz: 0.7 * size, tall: true });
  for (const sx of [1, -1]) blocks.push({ x: 0, z: 4 * sx * size, hx: 1.4 * size, hz: 0.6 * size, tall: false });
  return blocks;
}

const inBlock = (b, x, z, m) => Math.abs(x - b.x) <= b.hx + m && Math.abs(z - b.z) <= b.hz + m;

/** Only the columns stand tall enough to block a vacuum; the tombs are waist high. */
function canSee(blocks, a, b) {
  for (const k of blocks) {
    if (!k.tall) continue;
    for (let i = 1; i < 16; i++) {
      const t = i / 16;
      if (inBlock(k, a.x + (b.x - a.x) * t, a.z + (b.z - a.z) * t, 0)) return false;
    }
  }
  return true;
}

function strength(p, g) {
  const dx = g.x - p.x;
  const dz = g.z - p.z;
  const away = Math.hypot(dx, dz);
  const r = RADIUS[g.kind];
  if (away > RANGE + r) return null;
  const near = Math.min(1, Math.max(FAR, 1 - ((1 - FAR) * away) / RANGE));
  if (away < 1) return near;
  const along = Math.min(1, Math.max(-1, (dx * Math.sin(p.yaw) + dz * Math.cos(p.yaw)) / away));
  const off = Math.max(0, Math.acos(along) - Math.atan(r / away));
  const across = off / CONE;
  return across <= 1 ? near * (1 - (1 - EDGE) * across * across) : null;
}

function addGhost(state, kind, throughWall, rand) {
  const half = state.half;
  const inner = half - 1.5;
  let x;
  let z;
  let heading;
  let phase = 0;
  if (throughWall) {
    const along = between(rand, -inner, inner);
    const side = Math.floor(rand() * 4);
    const edge = half - 0.3;
    [x, z] = side === 0 ? [edge, along] : side === 1 ? [-edge, along] : side === 2 ? [along, edge] : [along, -edge];
    heading = Math.atan2(-x, -z);
    phase = PHASE_S;
  } else {
    x = 0;
    z = 0;
    for (let i = 0; i < 20; i++) {
      x = between(rand, -inner, inner);
      z = between(rand, -inner, inner);
      if (!state.blocks.some((b) => inBlock(b, x, z, 1))) break;
    }
    heading = between(rand, -3.2, 3.2);
  }
  const height = between(rand, LOW, HIGH);
  state.ghosts.push({
    id: state.nextId++,
    kind,
    x: round2(x),
    z: round2(z),
    y: round2(height),
    vx: 0,
    vz: 0,
    heading,
    wander: between(rand, 0.8, 2),
    height,
    phase,
    nextPhase: between(rand, 6, 13),
    drawn: {},
    together: 0,
    pullers: [],
    age: 0,
  });
}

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
  const edge = state.half - PLAYER_R;
  p.x = Math.max(-edge, Math.min(edge, p.x));
  p.z = Math.max(-edge, Math.min(edge, p.z));
}

function pickTarget(state, me, skill) {
  let best = null;
  let bestScore = -Infinity;
  for (const g of state.ghosts) {
    if (g.phase > 0) continue;
    const away = Math.hypot(g.x - me.x, g.z - me.z);
    const others = state.players.some((o) => o.seat !== me.seat && o.target === g.id) || g.pullers.some((s) => s !== me.seat);
    const value = g.kind === 'small' ? 1 : g.kind === 'gold' ? 1.5 + 2 * skill : others ? 2.5 : 0.25;
    const score = (value / (away + 3)) * (canSee(state.blocks, me, g) ? 1 : 0.5);
    if (score > bestScore) {
      bestScore = score;
      best = g.id;
    }
  }
  return best;
}

export default defineGame({
  meta: {
    name: 'Ghost Busting',
    players: [2, 8],
    controls: 'move_aim',
    seconds: SECONDS,
    goal: 'Aim your vacuum at the ghosts and hold action to suck them in',
    win: 'Most points when the clock runs out wins',
    rules: 'Ghosts drift about the haunted hall and slip out of the way of vacuum cones. Aim with the mouse and hold action to run your vacuum. A small ghost is worth one point, a gold one three, and the big one needs two vacuums on it at once to split four points.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    const size = crowd(n);
    const half = HALL_HALF * size;
    const blocks = hall(size);
    const ring = half * 0.72;
    const state = {
      half,
      blocks,
      ghosts: [],
      nextId: 0,
      spawns: [],
      goldIn: 0,
      goldMost: crowdCount(1, n),
      players: ctx.seats.map((s, i) => {
        const a = (i / n) * Math.PI * 2;
        let x = Math.sin(a) * ring;
        let z = Math.cos(a) * ring;
        for (let step = 0; step < 12; step++) {
          const found = [ring + step * 0.5, ring - step * 0.5].filter((r) => r < half - 1).find((r) => !blocks.some((b) => inBlock(b, Math.sin(a) * r, Math.cos(a) * r, PLAYER_R + 0.4)));
          if (found !== undefined) {
            x = Math.sin(a) * found;
            z = Math.cos(a) * found;
            break;
          }
        }
        return {
          seat: s.seat,
          x,
          z,
          vx: 0,
          vz: 0,
          r: PLAYER_R * s.body.radius,
          mass: s.body.mass,
          speed: s.body.speed,
          reach: 1 + (s.body.radius - 1) * (0.12 / 0.22),
          yaw: Math.atan2(-x, -z),
          points: 0,
          ghosts: 0,
          since: HOLD,
          power: 0,
          target: null,
          think: 0,
          aimOff: 0,
          strafe: 0,
          idle: false,
        };
      }),
    };
    state.goldIn = between(ctx.rand, 6, 10);
    for (let i = 0; i < crowdCount(SMALL_GHOSTS, n); i++) addGhost(state, 'small', false, ctx.rand);
    for (let i = 0; i < crowdCount(1, n); i++) addGhost(state, 'big', false, ctx.rand);
    return state;
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    const now = ctx.time + dt;
    for (const p of state.players) {
      const input = ctx.input(p.seat);
      if (input.aim && Math.hypot(input.aim.x - p.x, input.aim.z - p.z) > 0.3) p.yaw = Math.atan2(input.aim.x - p.x, input.aim.z - p.z);
      else if (!input.aim && Math.hypot(input.move.x, input.move.z) > 0.2) p.yaw = Math.atan2(input.move.x, input.move.z);
      p.since = input.held('action') || input.pressed('action') ? 0 : p.since + dt;
      p.power = p.since < HOLD ? Math.min(1, p.power + dt / SPIN_UP) : Math.max(0, p.power - dt * 3);
      moveBody(p, input.move, dt, state);
    }

    const caught = [];
    for (let gi = 0; gi < state.ghosts.length; gi++) {
      const g = state.ghosts[gi];
      const pulls = [];
      if (g.phase <= 0) {
        for (const p of state.players) {
          if (p.power <= 0 || p.since >= HOLD) continue;
          const s = strength(p, g);
          if (s === null || !canSee(state.blocks, p, g)) continue;
          pulls.push({ seat: p.seat, s: s * p.power * p.reach, x: p.x + Math.sin(p.yaw) * 0.8, z: p.z + Math.cos(p.yaw) * 0.8 });
        }
      }
      const turn = between(ctx.rand, -1.6, 1.6);
      const wander = between(ctx.rand, 0.8, 2.2);
      const height = between(ctx.rand, LOW, HIGH);
      const rest = between(ctx.rand, 6, 13);
      g.age += dt;
      g.pullers = pulls.map((q) => q.seat);

      if (g.kind === 'big') {
        const strengths = pulls.map((q) => q.s).sort((a, b) => b - a);
        if (strengths.length >= 2) g.together += (((strengths[0] + strengths[1]) / 2) * dt) / BIG_S;
        else g.together = Math.max(0, g.together - SLIP * dt);
        if (g.together >= 1) caught.push({ gi, seats: pulls.slice().sort((a, b) => b.s - a.s).slice(0, 2).map((q) => q.seat) });
      } else {
        for (const seat of Object.keys(g.drawn)) {
          if (pulls.some((q) => String(q.seat) === seat)) continue;
          g.drawn[seat] -= SLIP * dt;
          if (g.drawn[seat] <= 0) delete g.drawn[seat];
        }
        for (const q of pulls) g.drawn[q.seat] = (g.drawn[q.seat] || 0) + (q.s * dt) / CATCH_S;
        let best = null;
        for (const seat of Object.keys(g.drawn)) if (g.drawn[seat] >= 1 && (best === null || g.drawn[seat] > g.drawn[best])) best = seat;
        if (best !== null) caught.push({ gi, seats: [Number(best)] });
      }

      const speed = SPEED[g.kind];
      g.wander -= dt;
      if (g.wander <= 0) {
        g.wander = wander;
        g.heading += turn;
        g.height = height;
      }
      let wx = Math.sin(g.heading) * speed;
      let wz = Math.cos(g.heading) * speed;
      for (const p of state.players) {
        const dx = g.x - p.x;
        const dz = g.z - p.z;
        const away = Math.max(0.01, Math.hypot(dx, dz));
        if (away > RANGE * 1.3) continue;
        const lx = Math.sin(p.yaw);
        const lz = Math.cos(p.yaw);
        const along = (dx * lx + dz * lz) / away;
        if (along < Math.cos(CONE * 1.8)) continue;
        let sx = dx - lx * along * away;
        let sz = dz - lz * along * away;
        const side = Math.hypot(sx, sz);
        if (side < 0.05) {
          sx = -lz;
          sz = lx;
        } else {
          sx /= side;
          sz /= side;
        }
        const on = p.since < HOLD;
        const urgency = !on ? 0.5 : g.kind === 'gold' ? 2.6 : 2;
        wx += sx * speed * urgency;
        wz += sz * speed * urgency;
      }
      const total = Math.min(1, pulls.reduce((sum, q) => sum + q.s, 0) * 1.2);
      const held = g.kind === 'big' && pulls.length < 2 ? 0.6 : 0.85;
      wx *= 1 - total * held;
      wz *= 1 - total * held;
      const blend = Math.min(1, dt * 4);
      g.vx += (wx - g.vx) * blend;
      g.vz += (wz - g.vz) * blend;
      g.x += g.vx * dt;
      g.z += g.vz * dt;
      g.y += (g.height - g.y) * Math.min(1, dt * 1.5);

      const prog = progress(g);
      if (pulls.length && prog > 0) {
        const lead = pulls.reduce((a, b) => (b.s > a.s ? b : a));
        const reel = Math.min(0.5, prog * 2.5 * dt);
        g.x += (lead.x - g.x) * reel;
        g.z += (lead.z - g.z) * reel;
        g.y += (1.1 - g.y) * reel;
      }

      const half = state.half;
      if (g.phase > 0) {
        g.phase -= dt;
        const edge = half + 0.6;
        if (Math.abs(g.x) > edge) g.x = -Math.sign(g.x) * (half - 0.4);
        if (Math.abs(g.z) > edge) g.z = -Math.sign(g.z) * (half - 0.4);
        if (g.phase <= 0) {
          const inner = half - 0.6;
          g.x = Math.max(-inner, Math.min(inner, g.x));
          g.z = Math.max(-inner, Math.min(inner, g.z));
        }
      } else {
        const r = RADIUS[g.kind];
        const inner = half - r - 0.2;
        if (Math.abs(g.x) > inner) {
          g.x = Math.max(-inner, Math.min(inner, g.x));
          g.vx = -g.vx;
          g.heading = Math.atan2(g.vx, g.vz);
        }
        if (Math.abs(g.z) > inner) {
          g.z = Math.max(-inner, Math.min(inner, g.z));
          g.vz = -g.vz;
          g.heading = Math.atan2(g.vx, g.vz);
        }
        for (const b of state.blocks) {
          if ((!b.tall && g.y - r > 0.9) || !inBlock(b, g.x, g.z, r)) continue;
          const px = b.hx + r - Math.abs(g.x - b.x);
          const pz = b.hz + r - Math.abs(g.z - b.z);
          if (px < pz) {
            g.x += px * Math.sign(g.x - b.x || 1);
            g.vx = -g.vx;
          } else {
            g.z += pz * Math.sign(g.z - b.z || 1);
            g.vz = -g.vz;
          }
          g.heading = Math.atan2(g.vx, g.vz);
        }
        g.nextPhase -= dt;
        if (g.nextPhase <= 0 && prog < 0.2) {
          g.nextPhase = rest;
          g.drawn = {};
          g.together = 0;
          const ax = Math.abs(g.x);
          const az = Math.abs(g.z);
          const toWall = ax > az ? (g.x > 0 ? Math.PI / 2 : -Math.PI / 2) : g.z > 0 ? 0 : Math.PI;
          const fast = speed * 1.4;
          g.phase = Math.min(3, Math.max(0.8, (half - Math.max(ax, az)) / fast + 0.7));
          g.heading = toWall;
          g.vx = Math.sin(toWall) * fast;
          g.vz = Math.cos(toWall) * fast;
          ctx.emit({ kind: 'phase' });
        }
      }
      g.x = round2(g.x);
      g.z = round2(g.z);
      g.y = round2(g.y);
    }

    caught.sort((a, b) => b.gi - a.gi);
    for (const c of caught) {
      const g = state.ghosts.splice(c.gi, 1)[0];
      const share = Math.floor(POINTS[g.kind] / Math.max(1, c.seats.length));
      for (const seat of c.seats) {
        const p = state.players.find((q) => q.seat === seat);
        p.points += share;
        p.ghosts += 1;
      }
      ctx.emit({ kind: 'caught', ghost: g.kind, x: g.x, z: g.z });
      if (g.kind !== 'gold') state.spawns.push({ kind: g.kind, after: between(ctx.rand, 1.5, 3) });
    }
    for (let i = state.ghosts.length - 1; i >= 0; i--) {
      const g = state.ghosts[i];
      if (g.kind === 'gold' && g.age > GOLD_LIFE && progress(g) < 0.2) {
        state.ghosts.splice(i, 1);
        ctx.emit({ kind: 'escape', x: g.x, z: g.z });
      }
    }

    const ready = [];
    for (const s of state.spawns) s.after -= dt;
    for (const s of state.spawns) if (s.after <= 0) ready.push(s.kind);
    state.spawns = state.spawns.filter((s) => s.after > 0);
    state.goldIn -= dt;
    const golds = state.ghosts.filter((g) => g.kind === 'gold').length;
    if (state.goldIn <= 0 && golds < state.goldMost && now < SECONDS - 4) {
      state.goldIn = between(ctx.rand, 9, 15);
      ready.push('gold');
    }
    for (const kind of ready) {
      addGhost(state, kind, true, ctx.rand);
      ctx.emit({ kind: 'spawn', ghost: kind });
    }

    if (now >= SECONDS) {
      const rows = state.players.slice().sort((a, b) => b.points - a.points || b.ghosts - a.ghosts);
      const groups = [];
      let last = null;
      for (const p of rows) {
        const key = `${p.points}:${p.ghosts}`;
        if (groups.length && key === last) groups[groups.length - 1].push(p.seat);
        else groups.push([p.seat]);
        last = key;
      }
      ctx.end(groups);
    }
  },

  bot(state, seat, ctx) {
    const me = state.players.find((p) => p.seat === seat);
    const skill = ctx.skill(seat);
    me.think -= ctx.dt;
    if (me.think <= 0) {
      me.think = reaction(skill) * between(ctx.rand, 0.6, 1.2);
      me.target = pickTarget(state, me, skill);
      const wobble = aimError(skill) * 0.5;
      me.aimOff = between(ctx.rand, -wobble, wobble);
      me.strafe = [-1, 0, 1][Math.floor(ctx.rand() * 3)];
      me.idle = ctx.rand() < hesitation(skill) * 0.5;
    }
    const g = me.target === null ? null : state.ghosts.find((q) => q.id === me.target);
    if (!g) {
      const yaw = me.yaw + ctx.dt * 1.2;
      return {
        move: { x: Math.sin(yaw) * 0.5 * pace(skill), z: Math.cos(yaw) * 0.5 * pace(skill) },
        aim: { x: me.x + Math.sin(yaw) * 5, z: me.z + Math.cos(yaw) * 5 },
      };
    }
    const dx = g.x - me.x;
    const dz = g.z - me.z;
    const away = Math.max(0.01, Math.hypot(dx, dz));
    const sway = (1 - skill) * 0.3 * Math.sin(ctx.time * 2.3 + seat * 1.7);
    const want = Math.atan2(dx, dz) + me.aimOff + sway;
    const yaw = me.yaw + wrap(want - me.yaw) * Math.min(1, tracking(skill) * ctx.dt);
    const lx = Math.sin(yaw);
    const lz = Math.cos(yaw);
    const onIt = (dx * lx + dz * lz) / away > Math.cos(CONE * 0.9) && away < RANGE;
    const fire = !me.idle && (onIt || (me.since < HOLD && progress(g) > 0));
    const forward = away > RANGE * 0.55 ? 1 : away < 2.5 ? -0.6 : 0;
    // Forward is along the aim and strafe across it, as the first-person bots walk.
    let mx = lx * forward + lz * me.strafe * 0.4;
    let mz = lz * forward - lx * me.strafe * 0.4;
    const ml = Math.hypot(mx, mz);
    if (ml > 1) {
      mx /= ml;
      mz /= ml;
    }
    return {
      move: { x: mx * pace(skill), z: mz * pace(skill) },
      aim: { x: me.x + lx * 5, z: me.z + lz * 5 },
      action: fire,
    };
  },

  view(state, v) {
    const half = state.half;
    v.ground('wood');
    v.camera.frame(half + 1, half + 1, 60);
    v.box('floor', 0, 0, half * 2, half * 2, { h: 0.1, y: -0.1, color: 'dark' });
    v.box('wallN', 0, -half - 0.3, half * 2 + 1.2, 0.6, { h: 2.4, color: 'purple' });
    v.box('wallS', 0, half + 0.3, half * 2 + 1.2, 0.6, { h: 0.6, color: 'purple' });
    v.box('wallW', -half - 0.3, 0, 0.6, half * 2, { h: 1.2, color: 'purple' });
    v.box('wallE', half + 0.3, 0, 0.6, half * 2, { h: 1.2, color: 'purple' });
    state.blocks.forEach((b, i) => v.box(`block${i}`, b.x, b.z, b.hx * 2, b.hz * 2, { h: b.tall ? 4.2 : 0.9, color: b.tall ? 'stone' : 'light' }));
    for (const g of state.ghosts) {
      const color = g.kind === 'gold' ? 'gold' : g.kind === 'big' ? 'purple' : 'snow';
      const r = RADIUS[g.kind] * (1 - Math.min(0.6, progress(g) * 0.6));
      if (g.phase > 0) v.marker(`g${g.id}`, g.x, g.z, r + 0.2, { y: 0.05, color: 'light' });
      else v.ball(`g${g.id}`, g.x, g.z, r, { y: g.y - r, color });
    }
    for (const p of state.players) {
      const on = p.since < HOLD && p.power > 0;
      v.player(p.seat, p, { yaw: p.yaw, pose: on ? 'play' : 'idle' });
      v.box(`hose${p.seat}`, p.x + Math.sin(p.yaw) * 0.55, p.z + Math.cos(p.yaw) * 0.55, 0.22, 0.7, { h: 0.22, y: 0.9, yaw: p.yaw, color: 'seat', seat: p.seat });
      if (on) {
        for (let k = 1; k <= 3; k++) {
          const d = (RANGE / 3.4) * k;
          v.marker(`cone${p.seat}-${k}`, p.x + Math.sin(p.yaw) * d, p.z + Math.cos(p.yaw) * d, Math.tan(CONE) * d * p.power, { y: 0.06, color: 'seat', seat: p.seat });
        }
      }
    }
    v.hud({
      objective: 'Aim at a ghost and hold action to suck it in.',
      alert: state.ghosts.some((g) => g.kind === 'gold' && g.phase <= 0) ? 'A gold ghost is loose' : null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({ seat: p.seat, score: p.points })),
    });
  },

  effect(e, v) {
    if (e.kind === 'caught') {
      v.sound(e.ghost === 'gold' ? 'coin' : 'pop');
      v.burst(e.x, e.z, e.ghost === 'gold' ? 'gold' : 'light');
    } else if (e.kind === 'spawn') v.sound('bell');
  },
});
