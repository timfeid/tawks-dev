import { defineGame } from '@tawks/made-kit';

const TILE = 2.6;
const GRID = 7;
const CRACK_S = 2.4;
const DWELL_S = 0.35;
const FALL_S = 0.45;
const SECONDS = 75;
const ON_ITS_OWN = 25;
const RUN = 8.5;
const RUNNER_R = 0.55;
const ACCEL = 55;
const FRICTION = 9;

const crowd = (n) => Math.sqrt(Math.max(4, n) / 4);
const reaction = (s) => 0.12 + (1 - s) * 0.85;
const round2 = (n) => Math.round(n * 100) / 100;

const layouts = {};
function layout(grid) {
  if (layouts[grid]) return layouts[grid];
  const tiles = [];
  const side = grid * 2 + 1;
  const index = new Array(side * side).fill(-1);
  for (let col = -grid; col <= grid; col++) {
    for (let row = -grid; row <= grid; row++) {
      if (col * col + row * row > (grid + 0.6) * (grid + 0.6)) continue;
      index[(col + grid) * side + row + grid] = tiles.length;
      tiles.push({ col, row, x: col * TILE, z: row * TILE });
    }
  }
  const around = tiles.map((t) => {
    const out = [];
    for (let dc = -1; dc <= 1; dc++) {
      for (let dr = -1; dr <= 1; dr++) {
        const c = t.col + dc;
        const r = t.row + dr;
        if (Math.abs(c) > grid || Math.abs(r) > grid) continue;
        const i = index[(c + grid) * side + r + grid];
        if (i >= 0) out.push(i);
      }
    }
    return out;
  });
  layouts[grid] = { tiles, index, around };
  return layouts[grid];
}

function cell(grid, col, row) {
  if (col < -grid || col > grid || row < -grid || row > grid) return -1;
  return layout(grid).index[(col + grid) * (grid * 2 + 1) + row + grid];
}

const tileAt = (grid, x, z) => cell(grid, Math.round(x / TILE), Math.round(z / TILE));

function tileState(state, i, now) {
  if (i < 0) return 'gone';
  const at = state.cracked[i];
  if (!at) return 'solid';
  if (now < at + CRACK_S) return 'cracking';
  if (now < at + CRACK_S + FALL_S) return 'falling';
  return 'gone';
}
const standable = (s) => s === 'solid' || s === 'cracking';

function run(p, stick, dt) {
  const speed = RUN * p.speed;
  const push = Math.min(1, Math.hypot(stick.x, stick.z));
  if (push > 1e-3) {
    const l = Math.hypot(stick.x, stick.z);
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

function separate(ps) {
  for (let i = 0; i < ps.length; i++) {
    for (let j = i + 1; j < ps.length; j++) {
      const a = ps[i];
      const b = ps[j];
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
}

function steerTo(from, to) {
  const dx = to.x - from.x;
  const dz = to.z - from.z;
  const l = Math.hypot(dx, dz);
  return l < 1e-3 ? { x: 0, z: 0 } : { x: dx / l, z: dz / l };
}

function hopTo(state, from, bias, care, now) {
  const { tiles, around } = layout(state.grid);
  const current = tileAt(state.grid, from.x, from.z);
  // 2 solid, 1 cracking, 0 gone or falling.
  const code = state.cracked.map((at) => (!at ? 2 : now < at + CRACK_S ? 1 : 0));
  const score = (i) => {
    const t = tiles[i];
    let neighbours = 0;
    for (const j of around[i]) if (code[j] === 2) neighbours++;
    return Math.hypot(t.x - from.x, t.z - from.z) - neighbours * 2.2 + Math.sin(t.x * 1.71 + t.z * 2.13 + bias) * 0.8 + Math.hypot(t.x, t.z) * care;
  };
  const clear = (i) => {
    const t = tiles[i];
    for (let step = 1; step <= 12; step++) {
      const k = step / 12;
      const j = tileAt(state.grid, from.x + (t.x - from.x) * k, from.z + (t.z - from.z) * k);
      if (j < 0 || code[j] === 0) return false;
    }
    return true;
  };
  const best = (list) => {
    list.sort((p, q) => p.s - q.s || p.i - q.i);
    for (const c of list) if (clear(c.i)) return tiles[c.i];
    return null;
  };
  const near = [];
  const col = Math.round(from.x / TILE);
  const row = Math.round(from.z / TILE);
  for (let dc = -2; dc <= 2; dc++) {
    for (let dr = -2; dr <= 2; dr++) {
      const i = cell(state.grid, col + dc, row + dr);
      if (i < 0 || i === current || code[i] !== 2) continue;
      const t = tiles[i];
      if (Math.hypot(t.x - from.x, t.z - from.z) <= TILE * 1.8) near.push({ i, s: score(i) });
    }
  }
  let pick = best(near);
  if (!pick && current >= 0) {
    // A straight walk only crosses floor joined to this tile, so look no further than that.
    const all = [];
    const seen = code.map(() => false);
    seen[current] = true;
    const queue = [current];
    while (queue.length) {
      for (const i of around[queue.pop()]) {
        if (seen[i] || code[i] === 0) continue;
        seen[i] = true;
        queue.push(i);
        if (code[i] === 2) all.push({ i, s: score(i) });
      }
    }
    pick = best(all);
  }
  return pick ? { x: pick.x, z: pick.z } : null;
}

export default defineGame({
  meta: {
    name: 'Crumble Run',
    players: [2, 8],
    controls: 'move',
    seconds: SECONDS,
    goal: 'Keep moving onto fresh tiles before the floor gives way',
    win: 'The last one still on the floor wins',
    lose: 'Fall through a hole and you are out',
    rules: 'Every tile you stand on starts to crack and drops away a couple of seconds later. Running across is fine; stopping is what cracks it. After 25 seconds tiles start to go on their own.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    const size = crowd(n);
    const grid = Math.round(GRID * size);
    const spread = grid * TILE * 0.55;
    return {
      grid,
      size,
      next: ON_ITS_OWN,
      cracked: layout(grid).tiles.map(() => 0),
      players: ctx.seats.map((s, i) => {
        const a = (Math.PI * 2 * i) / n + 0.4;
        return {
          seat: s.seat,
          x: Math.cos(a) * spread,
          z: Math.sin(a) * spread,
          vx: 0,
          vz: 0,
          yaw: 0,
          y: 0,
          r: RUNNER_R * s.body.radius,
          size: s.body.radius,
          mass: s.body.mass,
          speed: s.body.speed,
          out: null,
          on: -1,
          dwell: 0,
          bias: round2(ctx.rand() * 20),
          react: null,
          goal: null,
        };
      }),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    const now = ctx.time + dt;
    const radius = (state.grid + 0.5) * TILE;
    const up = state.players.filter((p) => p.out === null);
    for (const p of state.players) {
      if (p.out !== null) {
        p.y -= 14 * dt;
        continue;
      }
      run(p, ctx.input(p.seat).move, dt);
      const d = Math.hypot(p.x, p.z);
      const edge = radius - p.r;
      if (d > edge && d > 1e-4) {
        p.x = (p.x / d) * edge;
        p.z = (p.z / d) * edge;
        p.vx *= 0.2;
        p.vz *= 0.2;
      }
    }
    separate(up);

    for (const p of up) {
      const here = tileAt(state.grid, p.x, p.z);
      if (p.on === here) p.dwell += dt;
      else {
        p.on = here;
        p.dwell = 0;
      }
      if (p.dwell < DWELL_S || here < 0 || tileState(state, here, now) !== 'solid') continue;
      state.cracked[here] = round2(now);
      const t = layout(state.grid).tiles[here];
      ctx.emit({ kind: 'crack', x: t.x, z: t.z });
    }

    if (now >= state.next) {
      state.next = round2(now + (1.4 + ctx.rand() * 1.4) / (state.size * state.size));
      const solid = [];
      for (let i = 0; i < state.cracked.length; i++) if (!state.cracked[i]) solid.push(i);
      if (solid.length) state.cracked[solid[Math.floor(ctx.rand() * solid.length)]] = round2(now);
    }

    for (let i = 0; i < state.cracked.length; i++) {
      const at = state.cracked[i];
      if (at && now >= at + CRACK_S && now - dt < at + CRACK_S) {
        const t = layout(state.grid).tiles[i];
        ctx.emit({ kind: 'tile_fall', x: t.x, z: t.z });
      }
    }

    for (const p of up) {
      if (standable(tileState(state, tileAt(state.grid, p.x, p.z), now))) continue;
      p.out = ctx.time;
      p.vx = 0;
      p.vz = 0;
      ctx.emit({ kind: 'drop', x: p.x, z: p.z });
    }

    const left = state.players.filter((p) => p.out === null).length;
    if (left <= 1 || ctx.time >= SECONDS) {
      const order = state.players
        .map((p) => ({ seat: p.seat, at: p.out === null ? Infinity : p.out }))
        .sort((a, b) => b.at - a.at);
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
    const me = state.players.find((p) => p.seat === seat);
    if (me.out !== null) return {};
    const skill = ctx.skill(seat);
    const now = ctx.time;
    const hereIndex = tileAt(state.grid, me.x, me.z);
    const under = tileState(state, hereIndex, now);
    if (me.goal) {
      const goalState = tileState(state, tileAt(state.grid, me.goal.x, me.goal.z), now);
      if (Math.hypot(me.x - me.goal.x, me.z - me.goal.z) > 0.25 && standable(goalState)) return { move: steerTo(me, me.goal) };
      me.goal = null;
    }
    if (under === 'solid') {
      me.react = round2(reaction(skill) * (0.75 + 0.35 * Math.abs(Math.sin(now + me.bias))));
      return {};
    }
    const conserve = Math.max(0, skill - 0.4) * 2.3;
    if (under === 'cracking' && state.cracked[hereIndex] + CRACK_S - now > CRACK_S - conserve) return {};
    if (me.react === null) me.react = reaction(skill);
    me.react -= ctx.dt;
    if (me.react > 0) return {};
    const target = hopTo(state, me, me.bias, -skill * 0.8, now);
    if (!target) return {};
    me.goal = target;
    return { move: steerTo(me, target) };
  },

  view(state, v) {
    const now = v.time;
    const radius = (state.grid + 0.5) * TILE;
    v.camera.frame(radius + 1, radius + 1, 58);
    v.disc('pad', 0, 0, radius + 1.5, { color: 'dark', y: -1.8, height: 0.8 });
    const { tiles } = layout(state.grid);
    let run = null;
    const flush = () => {
      if (!run) return;
      const len = run.to.row - run.from.row + 1;
      v.box(`s${run.at}`, run.from.x, (run.from.z + run.to.z) / 2, TILE * 0.94, TILE * len - TILE * 0.06, {
        h: 0.5,
        y: -0.5,
        color: (run.from.col & 1) === 0 ? 'snow' : 'light',
      });
      run = null;
    };
    // Untouched floor is drawn a column of tiles at a time, which keeps the frame small.
    for (let i = 0; i < tiles.length; i++) {
      const s = tileState(state, i, now);
      const t = tiles[i];
      if (s === 'solid') {
        if (run && run.to.col === t.col && run.to.row === t.row - 1) run.to = t;
        else {
          flush();
          run = { at: i, from: t, to: t };
        }
        continue;
      }
      flush();
      if (s === 'gone') continue;
      const at = state.cracked[i];
      const left = at ? at + CRACK_S - now : CRACK_S;
      const color = s === 'falling' ? 'danger' : left < 0.8 ? 'red' : left < 1.6 ? 'orange' : 'yellow';
      const drop = s === 'falling' ? (now - at - CRACK_S) * 6 : 0;
      v.box(`t${i}`, t.x, t.z, TILE * 0.94, TILE * 0.94, { h: 0.5, y: -0.5 - drop, color });
    }
    flush();
    for (const p of state.players) {
      v.player(p.seat, p, { y: p.out === null ? 0 : p.y, pose: p.out === null ? 'idle' : 'fall', hidden: p.out !== null && now - p.out > 1.5 });
    }
    v.hud({
      objective: 'Every tile you stand on gives way. Keep moving.',
      alert: now >= ON_ITS_OWN && now < ON_ITS_OWN + 3 ? 'The floor is falling on its own now' : null,
      timer: Math.max(0, SECONDS - now),
      scores: state.players.map((p) => ({ seat: p.seat, up: p.out === null })),
    });
  },

  effect(e, v) {
    if (e.kind === 'crack') v.sound('crack');
    else if (e.kind === 'tile_fall') v.sound('thud');
    else if (e.kind === 'drop') {
      v.sound('lose');
      v.burst(e.x, e.z, 'dark');
    }
  },
});
