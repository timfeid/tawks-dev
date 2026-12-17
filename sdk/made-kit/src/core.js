// The made kit core: what a game.js imports. Everything here is pure and runs
// the same in the server sandbox (QuickJS), in node and in the browser. It
// never touches the DOM, the clock or Math.random.
//
// Conventions: the floor is the x/z plane, y is up, distances are metres and
// time is seconds. A yaw of 0 faces +z and grows towards +x, so
// `Math.atan2(dx, dz)` is the yaw that faces along (dx, dz).

export const KIT_VERSION = 1;

export const COLORS = [
  'ice', 'water', 'danger', 'seat', 'gold', 'wood', 'snow', 'stone', 'grass', 'sand', 'lava',
  'light', 'dark', 'red', 'orange', 'yellow', 'green', 'blue', 'purple', 'pink',
];
export const POSES = ['idle', 'ride', 'cheer', 'sad', 'fall', 'sit', 'wave', 'play'];
export const GROUNDS = ['grass', 'stone', 'snow', 'wood', 'sand'];
export const SOUNDS = [
  'bump', 'hit', 'splash', 'crack', 'coin', 'win', 'lose', 'tick', 'bell', 'power', 'thud', 'pop',
  'blocked', 'confirm',
];
export const CONTROLS = ['move', 'move_action', 'move_aim', 'first_person', 'choose'];
/** 'screen': each key moves that way on screen. 'tank': up is throttle, down reverse, left and right turn the hull. */
export const STEERS = ['screen', 'tank'];
export const BUTTONS = ['action', 'alt', 'jump', 'crouch'];
export const DIRECTIONS = ['up', 'down', 'left', 'right'];
export const INPUTS = ['up', 'down', 'left', 'right', 'action'];
export const SKILLS = { relaxed: 0.15, steady: 0.4, sharp: 0.7, ruthless: 1 };
export const MAX_ENTITIES = 400;
export const MAX_SEATS = 8;
export const MAX_PATH_POINTS = 200;
export const MAX_CHOICES = 8;
export const MAX_PITCH = 1.45;

const fail = (where, message) => {
  throw new Error(`${where}: ${message}`);
};

const isFiniteNumber = (n) => typeof n === 'number' && Number.isFinite(n);

/** Declares a game. Checks its shape so a broken game fails at load, not mid-round. */
export function defineGame(game) {
  if (!game || typeof game !== 'object') fail('defineGame', 'pass one object: { meta, setup, tick, bot, view, effect }');
  const meta = game.meta;
  if (!meta || typeof meta !== 'object') fail('defineGame', 'meta is missing');
  if (typeof meta.name !== 'string' || !meta.name.trim()) fail('meta.name', 'give the game a name');
  if (typeof meta.rules !== 'string' || !meta.rules.trim()) fail('meta.rules', 'say how to play in a sentence or two');
  const players = meta.players;
  if (!Array.isArray(players) || players.length !== 2 || !players.every(Number.isInteger))
    fail('meta.players', 'use [min, max], e.g. [2, 8]');
  if (players[0] < 1 || players[1] > MAX_SEATS || players[0] > players[1])
    fail('meta.players', `min and max must be between 1 and ${MAX_SEATS}, min first`);
  if (!CONTROLS.includes(meta.controls)) fail('meta.controls', `use one of ${CONTROLS.join(', ')}`);
  if (!isFiniteNumber(meta.seconds) || meta.seconds < 5 || meta.seconds > 600)
    fail('meta.seconds', 'the longest a round may run, between 5 and 600');
  for (const key of ['goal', 'win', 'lose']) {
    const value = meta[key];
    if (value === undefined) continue;
    if (typeof value !== 'string' || !value.trim()) fail(`meta.${key}`, 'one short line of text');
    if (value.length > 90) fail(`meta.${key}`, 'keep it to one short line, at most 90 characters');
  }
  if (meta.steer !== undefined && !STEERS.includes(meta.steer)) fail('meta.steer', `use one of ${STEERS.join(', ')}`);
  if (meta.unused !== undefined) {
    if (!Array.isArray(meta.unused) || !meta.unused.every((u) => INPUTS.includes(u)))
      fail('meta.unused', `a list of the inputs the game ignores, from ${INPUTS.join(', ')}`);
  }
  for (const hook of ['setup', 'tick', 'bot', 'view'])
    if (typeof game[hook] !== 'function') fail('defineGame', `${hook} must be a function`);
  if (game.effect !== undefined && typeof game.effect !== 'function') fail('defineGame', 'effect must be a function when given');
  return game;
}

// ---------------------------------------------------------------- helpers

export const clamp = (n, lo, hi) => Math.min(hi, Math.max(lo, n));
export const lerp = (a, b, t) => a + (b - a) * t;

/** Length of a vector {x, z}. */
export const len = (v) => Math.hypot(v.x, v.z);

/** The vector scaled to length 1, or {0, 0} for a zero vector. */
export function norm(v) {
  const l = Math.hypot(v.x, v.z);
  return l > 1e-9 ? { x: v.x / l, z: v.z / l } : { x: 0, z: 0 };
}

/** `n` spawn points evenly around a circle, the first at -z (the far side). */
export function ring(n, radius, phase = 0) {
  const out = [];
  for (let i = 0; i < n; i++) {
    const a = phase + Math.PI + (i * Math.PI * 2) / Math.max(1, n);
    out.push({ x: Math.sin(a) * radius, z: Math.cos(a) * radius });
  }
  return out;
}

/** Tile centres of a cols × rows grid of `size` tiles, centred on the origin. */
export function grid(cols, rows, size) {
  const out = [];
  for (let r = 0; r < rows; r++)
    for (let c = 0; c < cols; c++)
      out.push({ col: c, row: r, x: (c - (cols - 1) / 2) * size, z: (r - (rows - 1) / 2) * size });
  return out;
}

/** A round physics body. `r` is its radius, `mass` how hard it is to shove. */
export function body(x, z, { r = 0.6, mass = 1, yaw = 0 } = {}) {
  return { x, z, vx: 0, vz: 0, r, mass, yaw };
}

/**
 * Moves a body towards `move` (a stick, length up to 1) at up to `speed`.
 * It speeds up at `accel` m/s², and with no input it slows at
 * `accel * friction`, so a low friction feels like ice.
 */
export function steer(b, move, dt, { speed = 6, accel = 20, friction = 0.5 } = {}) {
  let mx = move ? move.x || 0 : 0;
  let mz = move ? move.z || 0 : 0;
  const m = Math.hypot(mx, mz);
  if (m > 1) { mx /= m; mz /= m; }
  const active = m > 0.05;
  const tx = active ? mx * speed : 0;
  const tz = active ? mz * speed : 0;
  const dvx = tx - b.vx;
  const dvz = tz - b.vz;
  const dv = Math.hypot(dvx, dvz);
  const step = (active ? accel : accel * friction) * dt;
  if (dv <= step) { b.vx = tx; b.vz = tz; } else { b.vx += (dvx / dv) * step; b.vz += (dvz / dv) * step; }
  b.x += b.vx * dt;
  b.z += b.vz * dt;
  if (active) b.yaw = Math.atan2(mx, mz);
  return b;
}

/**
 * Hull steering for boats, karts and anything that slides (pair it with
 * meta.steer = 'tank'). Up on the stick is throttle along the way the body
 * faces, down is reverse or brake, left and right turn the hull (right turns
 * clockwise on screen, so the yaw falls). The heading turns at `turn` rad/s,
 * but the velocity only swings round to it at `grip` per second, so a low
 * grip slides wide on turns. Turning needs some speed, like a real hull.
 * Off the throttle it coasts to a stop in about two seconds; down brakes.
 */
export function drift(b, move, dt, { thrust = 14, reverse = 6, brake = 14, turn = 1.9, grip = 1.4, speed = 9, drag = 0.5, coast = 1.6 } = {}) {
  const throttle = move ? -(move.z || 0) : 0;
  const steerIn = move ? move.x || 0 : 0;
  const sp = Math.hypot(b.vx, b.vz);
  const authority = Math.min(1, 0.35 + sp / 3);
  b.yaw = (b.yaw || 0) - steerIn * turn * authority * dt;
  const hx = Math.sin(b.yaw);
  const hz = Math.cos(b.yaw);
  const along = b.vx * hx + b.vz * hz;
  if (throttle > 0) {
    b.vx += hx * throttle * thrust * dt;
    b.vz += hz * throttle * thrust * dt;
  } else if (throttle < 0 && along > 0.3) {
    // Down while going forward brakes hard before it reverses.
    const cut = Math.min(along, -throttle * brake * dt);
    b.vx -= hx * cut;
    b.vz -= hz * cut;
  } else if (throttle < 0) {
    b.vx += hx * throttle * reverse * dt;
    b.vz += hz * throttle * reverse * dt;
  }
  const along2 = b.vx * hx + b.vz * hz;
  const k = Math.min(1, grip * dt);
  b.vx -= (b.vx - hx * along2) * k;
  b.vz -= (b.vz - hz * along2) * k;
  // Off the throttle the water slows the hull quickly, so it settles within a couple of seconds.
  const d = Math.exp(-(drag + (Math.abs(throttle) < 0.05 ? coast : 0)) * dt);
  b.vx *= d;
  b.vz *= d;
  const s = Math.hypot(b.vx, b.vz);
  if (s > speed) { b.vx *= speed / s; b.vz *= speed / s; }
  b.x += b.vx * dt;
  b.z += b.vz * dt;
  return b;
}

/** A burst of speed along `dir`, or along the way the body faces when `dir` is zero. */
export function dash(b, dir, power) {
  let d = dir ? norm(dir) : { x: 0, z: 0 };
  if (d.x === 0 && d.z === 0) d = { x: Math.sin(b.yaw || 0), z: Math.cos(b.yaw || 0) };
  b.vx = d.x * power;
  b.vz = d.z * power;
  b.yaw = Math.atan2(d.x, d.z);
  return b;
}

/**
 * Pushes overlapping bodies apart and bounces them off each other, the
 * lighter one moving more. `bounce` 0 is a dead stop, 1 a perfect bounce.
 * Returns the pairs that touched this call, as [a, b].
 */
export function collide(bodies, { bounce = 0.8 } = {}) {
  const hits = [];
  for (let i = 0; i < bodies.length; i++) {
    for (let j = i + 1; j < bodies.length; j++) {
      const a = bodies[i];
      const b = bodies[j];
      let dx = b.x - a.x;
      let dz = b.z - a.z;
      let d = Math.hypot(dx, dz);
      const reach = a.r + b.r;
      if (d >= reach) continue;
      if (d < 1e-6) { dx = 1; dz = 0; d = 0; } else { dx /= d; dz /= d; }
      const ma = a.mass || 1;
      const mb = b.mass || 1;
      const overlap = reach - d;
      const pa = mb / (ma + mb);
      const pb = ma / (ma + mb);
      a.x -= dx * overlap * pa; a.z -= dz * overlap * pa;
      b.x += dx * overlap * pb; b.z += dz * overlap * pb;
      const rel = (b.vx - a.vx) * dx + (b.vz - a.vz) * dz;
      if (rel < 0) {
        const impulse = (-(1 + bounce) * rel) / (1 / ma + 1 / mb);
        a.vx -= (impulse / ma) * dx; a.vz -= (impulse / ma) * dz;
        b.vx += (impulse / mb) * dx; b.vz += (impulse / mb) * dz;
      }
      hits.push([a, b]);
    }
  }
  return hits;
}

/** Keeps a body inside a shape, bouncing it off the edge. Returns true when it hit the edge. */
export function keepInside(b, shape, { bounce = 0.5 } = {}) {
  const cx = shape.x || 0;
  const cz = shape.z || 0;
  const r = b.r || 0;
  if (shape.r !== undefined) {
    const dx = b.x - cx;
    const dz = b.z - cz;
    const d = Math.hypot(dx, dz);
    const max = shape.r - r;
    if (d <= max || d < 1e-9) return false;
    const nx = dx / d;
    const nz = dz / d;
    b.x = cx + nx * max;
    b.z = cz + nz * max;
    const out = b.vx * nx + b.vz * nz;
    if (out > 0) { b.vx -= (1 + bounce) * out * nx; b.vz -= (1 + bounce) * out * nz; }
    return true;
  }
  let hit = false;
  const hx = shape.w / 2 - r;
  const hz = shape.d / 2 - r;
  if (b.x < cx - hx) { b.x = cx - hx; if (b.vx < 0) b.vx = -b.vx * bounce; hit = true; }
  if (b.x > cx + hx) { b.x = cx + hx; if (b.vx > 0) b.vx = -b.vx * bounce; hit = true; }
  if (b.z < cz - hz) { b.z = cz - hz; if (b.vz < 0) b.vz = -b.vz * bounce; hit = true; }
  if (b.z > cz + hz) { b.z = cz + hz; if (b.vz > 0) b.vz = -b.vz * bounce; hit = true; }
  return hit;
}

export const dist = (a, b) => Math.hypot(b.x - a.x, b.z - a.z);

/** The yaw from `a` that faces `b`. */
export const angle = (a, b) => Math.atan2(b.x - a.x, b.z - a.z);

/** Is point `p` inside `{x, z, r}` (a circle) or `{x, z, w, d}` (an upright box)? */
export function inside(p, shape) {
  const cx = shape.x || 0;
  const cz = shape.z || 0;
  if (shape.r !== undefined) return Math.hypot(p.x - cx, p.z - cz) <= shape.r;
  return Math.abs(p.x - cx) <= shape.w / 2 && Math.abs(p.z - cz) <= shape.d / 2;
}

/** The item of `list` closest to `from`, or null for an empty list. */
export function nearest(from, list) {
  let best = null;
  let bestD = Infinity;
  for (const item of list) {
    const d = dist(from, item);
    if (d < bestD) { bestD = d; best = item; }
  }
  return best;
}

/**
 * A bot's stick towards `target`. A lower `skill` (0 to 1) wobbles more and
 * moves slower; it eases off when it arrives.
 */
export function seek(b, target, skill = 0.4) {
  const s = clamp(skill, 0, 1);
  const dx = target.x - b.x;
  const dz = target.z - b.z;
  const d = Math.hypot(dx, dz);
  if (d < 0.05) return { x: 0, z: 0 };
  const wobble = (1 - s) * 0.6 * Math.sin(b.x * 1.7 + b.z * 2.3);
  const a = Math.atan2(dx, dz) + wobble;
  const pace = (0.62 + 0.38 * s) * Math.min(1, d / 0.8);
  return { x: Math.sin(a) * pace, z: Math.cos(a) * pace };
}

/** A stick pointing away from `threat`, for running away. */
export function flee(b, threat, skill = 0.4) {
  return seek(b, { x: b.x * 2 - threat.x, z: b.z * 2 - threat.z }, skill);
}

/**
 * Placements from elimination order. Each player has `seat` and `out`: null
 * while still in, else the time they went out. Still-in players share first;
 * later outs place higher; equal outs tie. Returns tied groups of seats,
 * best first, e.g. [[3], [1, 4], [2]].
 */
export function rankOuts(players, key = 'out') {
  return rankBy(players, (p) => (p[key] === null || p[key] === undefined ? Infinity : p[key]));
}

/** Placements by score, highest first (or lowest first with `{ lowWins: true }`). Equal scores tie. */
export function rankBy(players, score, { lowWins = false } = {}) {
  const scored = players.map((p) => ({ seat: p.seat, s: typeof score === 'function' ? score(p) : p[score] }));
  scored.sort((a, b) => (lowWins ? a.s - b.s : b.s - a.s) || a.seat - b.seat);
  const groups = [];
  let last;
  for (const p of scored) {
    if (groups.length && p.s === last) groups[groups.length - 1].push(p.seat);
    else groups.push([p.seat]);
    last = p.s;
  }
  return groups;
}

/** A random item of `list`, using `rand` (ctx.rand). */
export const pick = (rand, list) => list[Math.floor(rand() * list.length)];

/** A shuffled copy of `list`, using `rand` (ctx.rand). */
export function shuffle(rand, list) {
  const out = list.slice();
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

/** A seeded random number generator returning [0, 1). The runner gives games one as ctx.rand. */
export function seeded(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}


// ------------------------------------------------------- first person

/** The unit vector a player at `yaw` looking up by `pitch` (radians) sees along, as {x, y, z}. */
export function look(yaw, pitch = 0) {
  const cp = Math.cos(pitch);
  return { x: Math.sin(yaw) * cp, y: Math.sin(pitch), z: Math.cos(yaw) * cp };
}

/** The shortest turn from angle `a` to angle `b`, from -PI to PI. */
export const turnTo = (a, b) => Math.atan2(Math.sin(b - a), Math.cos(b - a));

/**
 * A solid box for first person games: centred on (x, z) on the floor, `w`
 * by `d` across, from height `y` up to `y + h`. Draw it with
 * `v.box(id, s.x, s.z, s.w, s.d, { y: s.y, h: s.h })`. One with `y` above
 * zero floats: a bridge to walk under, a canopy.
 */
export function solid(x, z, w, d, { y = 0, h = 1 } = {}) {
  return { x, z, w, d, y, h };
}

const overXZ = (s, x, z, margin) => Math.abs(x - s.x) <= s.w / 2 + margin && Math.abs(z - s.z) <= s.d / 2 + margin;

/** The top of the floor or of the highest grounded solid under (x, z). */
export function groundAt(solids, x, z) {
  let top = 0;
  for (const s of solids.indexed ? solids.box(x, z, x, z) : solids) if (s.y === 0 && overXZ(s, x, z, 0)) top = Math.max(top, s.h);
  return top;
}

/**
 * A grid over many solids so walk, castRay and canSee only test the ones
 * near the body or along the ray. Build it once per layout (outside the
 * state, which must stay plain JSON) and pass it wherever solids go.
 */
export function solidIndex(solids, cell = 4) {
  const cells = new Map();
  const key = (cx, cz) => cx * 65536 + cz;
  solids.forEach((s, i) => {
    const x0 = Math.floor((s.x - s.w / 2) / cell);
    const x1 = Math.floor((s.x + s.w / 2) / cell);
    const z0 = Math.floor((s.z - s.d / 2) / cell);
    const z1 = Math.floor((s.z + s.d / 2) / cell);
    for (let cx = x0; cx <= x1; cx++)
      for (let cz = z0; cz <= z1; cz++) {
        const k = key(cx, cz);
        if (!cells.has(k)) cells.set(k, []);
        cells.get(k).push(i);
      }
  });
  const stamps = new Array(solids.length).fill(0);
  let stamp = 0;
  const collect = (out, cx, cz) => {
    const list = cells.get(key(cx, cz));
    if (!list) return;
    for (const i of list) {
      if (stamps[i] === stamp) continue;
      stamps[i] = stamp;
      out.push(solids[i]);
    }
  };
  return {
    indexed: true,
    all: solids,
    /** Solids touching the box from (x0, z0) to (x1, z1). */
    box(x0, z0, x1, z1) {
      stamp += 1;
      const out = [];
      for (let cx = Math.floor(x0 / cell); cx <= Math.floor(x1 / cell); cx++)
        for (let cz = Math.floor(z0 / cell); cz <= Math.floor(z1 / cell); cz++) collect(out, cx, cz);
      return out;
    },
    /** Solids in the cells a ray from (x, z) along (dx, dz) crosses within `range` (dx, dz unit along the floor). */
    ray(x, z, dx, dz, range) {
      stamp += 1;
      const out = [];
      if (!Number.isFinite(x + z + dx + dz + range)) return solids.slice();
      let cx = Math.floor(x / cell);
      let cz = Math.floor(z / cell);
      const stepX = dx > 0 ? 1 : -1;
      const stepZ = dz > 0 ? 1 : -1;
      const tdx = Math.abs(dx) < 1e-9 ? Infinity : cell / Math.abs(dx);
      const tdz = Math.abs(dz) < 1e-9 ? Infinity : cell / Math.abs(dz);
      let tx = Math.abs(dx) < 1e-9 ? Infinity : (dx > 0 ? (cx + 1) * cell - x : x - cx * cell) / Math.abs(dx);
      let tz = Math.abs(dz) < 1e-9 ? Infinity : (dz > 0 ? (cz + 1) * cell - z : z - cz * cell) / Math.abs(dz);
      for (let guard = 0; guard < 2048; guard++) {
        collect(out, cx, cz);
        // A ray through a cell's corner may only graze its neighbours, so take both.
        if (Math.abs(tx - tz) < 1e-6) {
          collect(out, cx + stepX, cz);
          collect(out, cx, cz + stepZ);
        }
        if (Math.min(tx, tz) > range) break;
        if (tx < tz) {
          cx += stepX;
          tx += tdx;
        } else {
          cz += stepZ;
          tz += tdz;
        }
      }
      return out;
    },
  };
}

/**
 * A first person body: {x, y, z, vx, vy, vz, yaw, ground}. `y` is its feet.
 * Make one with fpBody(x, z, { yaw }).
 */
export function fpBody(x, z, { yaw = 0, y = 0 } = {}) {
  return { x, y, z, vx: 0, vy: 0, vz: 0, yaw, ground: true };
}

/**
 * Runs and jumps a first person body among `solids` for one tick. `move` is
 * the stick relative to the view (up, -z, is forward along `b.yaw`), `jump`
 * and `crouch` are held buttons. It walks up steps lower than `step`, lands
 * on tops, bumps its head on floating solids, slides along walls and stays
 * inside `bounds` ({w, d} centred on the origin). Returns the body.
 */
export function walk(b, move, dt, {
  solids = [], bounds = null, speed = 7, crouchSpeed = 0.42, accel = 60, friction = 8, air = 0.35,
  jumpSpeed = 5.4, gravity = 16, r = 0.45, height = 1.7, crouchHeight = 1.15, step = 0.2,
  jump = false, crouch = false,
} = {}) {
  let mx = move ? move.x || 0 : 0;
  let mz = move ? move.z || 0 : 0;
  const m = Math.hypot(mx, mz);
  if (m > 1) { mx /= m; mz /= m; }
  const sy = Math.sin(b.yaw || 0);
  const cy = Math.cos(b.yaw || 0);
  const wx = sy * -mz - cy * mx;
  const wz = cy * -mz + sy * mx;
  const wl = Math.hypot(wx, wz);
  const control = b.ground ? 1 : air;
  const top = crouch && b.ground ? speed * crouchSpeed : speed;
  if (wl > 1e-3) {
    const ux = wx / wl;
    const uz = wz / wl;
    const along = b.vx * ux + b.vz * uz;
    const add = Math.max(0, top * wl - along);
    const dv = Math.min(accel * control * dt, add);
    b.vx += ux * dv;
    b.vz += uz * dv;
  }
  if (b.ground) {
    const sp = Math.hypot(b.vx, b.vz);
    if (sp > 0) {
      const keep = Math.max(0, sp - sp * friction * dt) / sp;
      b.vx *= keep;
      b.vz *= keep;
    }
    if (jump && !crouch) {
      b.vy = jumpSpeed;
      b.ground = false;
    }
  }
  b.vy -= gravity * dt;
  const feet = b.y;
  const tall = crouch ? crouchHeight : height;
  b.x += b.vx * dt;
  b.z += b.vz * dt;
  b.y += b.vy * dt;
  // Only solids within reach of where the body is now can touch it this tick.
  const near = [];
  const pool = solids.indexed ? solids.box(b.x - r - 0.1, b.z - r - 0.1, b.x + r + 0.1, b.z + r + 0.1) : solids;
  for (let i = 0; i < pool.length; i++) {
    const s = pool[i];
    if (Math.abs(b.x - s.x) <= s.w / 2 + r + 0.05 && Math.abs(b.z - s.z) <= s.d / 2 + r + 0.05) near.push(s);
  }
  let floor = 0;
  for (const s of near) {
    const roof = s.y + s.h;
    if (overXZ(s, b.x, b.z, r) && feet + 1e-3 >= roof - step && roof > floor) floor = roof;
  }
  if (b.y <= floor) {
    b.y = floor;
    b.vy = 0;
    b.ground = true;
  } else b.ground = false;
  for (const s of near) {
    if (s.y > 0 && b.vy > 0 && overXZ(s, b.x, b.z, r * 0.5) && feet + tall <= s.y + 0.05 && b.y + tall > s.y) {
      b.y = s.y - tall;
      b.vy = 0;
    }
  }
  for (const s of near) {
    if (b.y >= s.y + s.h - 0.01 || b.y + tall <= s.y) continue;
    const nx = clamp(b.x, s.x - s.w / 2, s.x + s.w / 2);
    const nz = clamp(b.z, s.z - s.d / 2, s.z + s.d / 2);
    const dx = b.x - nx;
    const dz = b.z - nz;
    const d = Math.hypot(dx, dz);
    if (d > r) continue;
    if (d > 1e-4) {
      b.x += (dx / d) * (r - d);
      b.z += (dz / d) * (r - d);
      const into = b.vx * (dx / d) + b.vz * (dz / d);
      if (into < 0) { b.vx -= (dx / d) * into; b.vz -= (dz / d) * into; }
    } else {
      const faces = [
        [Math.abs(b.x - (s.x - s.w / 2)), () => (b.x = s.x - s.w / 2 - r)],
        [Math.abs(s.x + s.w / 2 - b.x), () => (b.x = s.x + s.w / 2 + r)],
        [Math.abs(b.z - (s.z - s.d / 2)), () => (b.z = s.z - s.d / 2 - r)],
        [Math.abs(s.z + s.d / 2 - b.z), () => (b.z = s.z + s.d / 2 + r)],
      ];
      faces.sort((p, q) => p[0] - q[0]);
      faces[0][1]();
    }
  }
  if (bounds) {
    const hx = bounds.w / 2 - r;
    const hz = bounds.d / 2 - r;
    if (Math.abs(b.x) > hx) { b.x = clamp(b.x, -hx, hx); b.vx = 0; }
    if (Math.abs(b.z) > hz) { b.z = clamp(b.z, -hz, hz); b.vz = 0; }
  }
  return b;
}

/** How far along a ray from `o` along unit `dir` (both {x, y, z}) it meets solid `s`, or null. */
export function rayBox(o, dir, s) {
  let near = 0;
  let far = Infinity;
  for (let axis = 0; axis < 3; axis++) {
    const p = axis === 0 ? o.x : axis === 1 ? o.y : o.z;
    const d = axis === 0 ? dir.x : axis === 1 ? dir.y : dir.z;
    const lo = axis === 0 ? s.x - s.w / 2 : axis === 1 ? s.y : s.z - s.d / 2;
    const hi = axis === 0 ? s.x + s.w / 2 : axis === 1 ? s.y + s.h : s.z + s.d / 2;
    if (d > -1e-6 && d < 1e-6) {
      if (p < lo || p > hi) return null;
      continue;
    }
    let t0 = (lo - p) / d;
    let t1 = (hi - p) / d;
    if (t0 > t1) {
      const swap = t0;
      t0 = t1;
      t1 = swap;
    }
    if (t0 > near) near = t0;
    if (t1 < far) far = t1;
    if (near > far) return null;
  }
  return far < 0 ? null : near;
}

/** How far along a ray it meets an upright cylinder {x, y, z, r, h} (a standing player, y at its feet), or null. */
export function rayUpright(o, dir, c) {
  const ox = o.x - c.x;
  const oz = o.z - c.z;
  const a = dir.x * dir.x + dir.z * dir.z;
  if (a < 1e-6) return null;
  const bq = 2 * (ox * dir.x + oz * dir.z);
  const cq = ox * ox + oz * oz - c.r * c.r;
  const disc = bq * bq - 4 * a * cq;
  if (disc < 0) return null;
  const root = Math.sqrt(disc);
  for (const t of [(-bq - root) / (2 * a), (-bq + root) / (2 * a)]) {
    if (t < 0) continue;
    const y = o.y + dir.y * t;
    if (y >= (c.y || 0) && y <= (c.y || 0) + c.h) return t;
  }
  return null;
}

/**
 * How far a ray from `o` along unit `dir` travels before a solid, the edge of
 * `bounds` ({w, d} centred on the origin), the floor or `ceiling` stops it,
 * at most `range`. The first person hitscan: compare it with rayUpright to
 * see whether a player is hit before the wall.
 */
export function castRay(o, dir, { solids = [], bounds = null, range = 100, ceiling = 8 } = {}) {
  let best = range;
  // Solids nowhere near the ray's stretch of floor are skipped without the full test.
  const ex = o.x + dir.x * range;
  const ez = o.z + dir.z * range;
  const minX = Math.min(o.x, ex);
  const maxX = Math.max(o.x, ex);
  const minZ = Math.min(o.z, ez);
  const maxZ = Math.max(o.z, ez);
  let pool = solids;
  if (solids.indexed) {
    const flat = Math.hypot(dir.x, dir.z);
    pool = flat < 1e-6 ? solids.box(o.x, o.z, o.x, o.z) : solids.ray(o.x, o.z, dir.x / flat, dir.z / flat, range * flat);
  }
  for (let i = 0; i < pool.length; i++) {
    const s = pool[i];
    if (s.x + s.w / 2 < minX || s.x - s.w / 2 > maxX || s.z + s.d / 2 < minZ || s.z - s.d / 2 > maxZ) continue;
    const t = rayBox(o, dir, s);
    if (t !== null && t < best) best = t;
  }
  if (bounds) {
    if (Math.abs(dir.x) > 1e-4) {
      const t = ((dir.x > 0 ? bounds.w / 2 : -bounds.w / 2) - o.x) / dir.x;
      if (t > 0 && t < best) best = t;
    }
    if (Math.abs(dir.z) > 1e-4) {
      const t = ((dir.z > 0 ? bounds.d / 2 : -bounds.d / 2) - o.z) / dir.z;
      if (t > 0 && t < best) best = t;
    }
  }
  if (Math.abs(dir.y) > 1e-4) {
    const t = ((dir.y > 0 ? ceiling : 0) - o.y) / dir.y;
    if (t > 0 && t < best) best = t;
  }
  return best;
}

/** Whether point `to` can be seen from `from` (both {x, y, z}) with solids in the way. */
export function canSee(from, to, opts = {}) {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  const dz = to.z - from.z;
  const d = Math.hypot(dx, dy, dz);
  if (d < 1e-3) return true;
  return castRay(from, { x: dx / d, y: dy / d, z: dz / d }, { ...opts, range: d + 1 }) >= d - 0.2;
}

// ------------------------------------------------------------- tracks

/**
 * A track through `points` ([[x, z], ...] or [{x, z}, ...]): `length`, and
 * `at(s)` giving {x, z, yaw} that far along it (clamped to the ends). For
 * rails, roads and racing lines; draw it with v.path.
 */
export function track(points) {
  const pts = points.map((p) => (Array.isArray(p) ? { x: p[0], z: p[1] } : { x: p.x, z: p.z }));
  if (pts.length < 2) fail('track', 'give at least 2 points');
  const reach = [0];
  for (let i = 1; i < pts.length; i++) reach.push(reach[i - 1] + Math.hypot(pts[i].x - pts[i - 1].x, pts[i].z - pts[i - 1].z));
  const length = reach[reach.length - 1];
  return {
    points: pts,
    length,
    at(s) {
      const along = clamp(s, 0, length);
      let i = 0;
      while (i < pts.length - 2 && along > reach[i + 1]) i++;
      const a = pts[i];
      const b = pts[i + 1];
      const span = Math.max(1e-4, reach[i + 1] - reach[i]);
      const t = (along - reach[i]) / span;
      return { x: a.x + (b.x - a.x) * t, z: a.z + (b.z - a.z) * t, yaw: Math.atan2(b.x - a.x, b.z - a.z) };
    },
  };
}

// ------------------------------------------------------------ the scene

const round = (n) => Math.round(n * 100) / 100;

function num(where, name, n, fallback) {
  if (n === undefined || n === null) {
    if (fallback === undefined) fail(where, `${name} is missing`);
    return fallback;
  }
  if (!isFiniteNumber(n)) fail(where, `${name} must be a finite number, got ${n}`);
  return round(n);
}

function color(where, c, fallback) {
  if (c === undefined || c === null) return fallback;
  if (!COLORS.includes(c)) fail(where, `unknown color '${c}'; use one of ${COLORS.join(', ')}`);
  return c;
}

function text(where, s, max) {
  if (s === undefined || s === null || s === false) return null;
  if (typeof s !== 'string' && typeof s !== 'number') fail(where, 'must be text');
  const out = String(s);
  return out.length > max ? out.slice(0, max) : out;
}

/**
 * The scene builder a game's `view(state, v)` and `effect(event, v)` draw
 * with. `build()` returns a scene frame (see scene.ts). The runner makes one
 * per frame; games never call this themselves.
 */
export function createView({ n = 0, t = 0, seats = [] } = {}) {
  const entities = [];
  const ids = new Set();
  const effects = [];
  const stage = { water: false, ground: null };
  let camera = null;
  let hud = { objective: null, alert: null, timer: null, scores: [], meter: null };

  const add = (where, e) => {
    if (typeof e.id !== 'string' || !e.id || e.id.length > 48) fail(where, 'the id must be text of 1 to 48 characters');
    if (ids.has(e.id)) fail(where, `the id '${e.id}' is used twice in one frame`);
    if (entities.length >= MAX_ENTITIES) fail(where, `a frame can hold at most ${MAX_ENTITIES} things`);
    ids.add(e.id);
    entities.push(e);
  };
  const flags = (e, opts) => {
    if (opts.hidden) e.hidden = true;
    return e;
  };
  const seatOf = (where, seat) => {
    if (!Number.isInteger(seat) || seat < 1 || seat > MAX_SEATS) fail(where, `seat must be 1 to ${MAX_SEATS}, got ${seat}`);
    return seat;
  };

  const v = {
    time: t,
    frame: n,
    seats,

    player(seat, b, opts = {}) {
      const where = `v.player(${seat})`;
      seatOf(where, seat);
      if (!b) fail(where, 'pass the body, e.g. v.player(p.seat, p)');
      const pose = opts.pose === undefined ? 'idle' : opts.pose;
      if (!POSES.includes(pose)) fail(where, `unknown pose '${pose}'; use one of ${POSES.join(', ')}`);
      const e = {
        id: `p${seat}`, kind: 'player', seat,
        x: num(where, 'x', b.x), y: num(where, 'y', opts.y, 0), z: num(where, 'z', b.z),
        r: num(where, 'r', b.r, 0.6), yaw: num(where, 'yaw', opts.yaw === undefined ? b.yaw : opts.yaw, 0),
        pose,
      };
      if (opts.eye !== undefined) e.h = clamp(num(where, 'eye', opts.eye), 0.2, 4);
      add(where, flags(e, opts));
    },
    disc(id, x, z, r, opts = {}) {
      const where = `v.disc('${id}')`;
      add(where, flags({
        id: String(id), kind: 'disc',
        x: num(where, 'x', x), y: num(where, 'y', opts.y, 0), z: num(where, 'z', z),
        r: num(where, 'r', r), h: num(where, 'height', opts.height, 0.2),
        color: color(where, opts.color, 'stone'), ...(opts.seat ? { seat: seatOf(where, opts.seat) } : {}),
      }, opts));
    },
    box(id, x, z, w, d, opts = {}) {
      const where = `v.box('${id}')`;
      add(where, flags({
        id: String(id), kind: 'box',
        x: num(where, 'x', x), y: num(where, 'y', opts.y, 0), z: num(where, 'z', z),
        w: num(where, 'w', w), d: num(where, 'd', d), h: num(where, 'h', opts.h, 1),
        yaw: num(where, 'yaw', opts.yaw, 0),
        color: color(where, opts.color, 'wood'), ...(opts.seat ? { seat: seatOf(where, opts.seat) } : {}),
      }, opts));
    },
    ball(id, x, z, r, opts = {}) {
      const where = `v.ball('${id}')`;
      add(where, flags({
        id: String(id), kind: 'ball',
        x: num(where, 'x', x), y: num(where, 'y', opts.y, 0), z: num(where, 'z', z),
        r: num(where, 'r', r), yaw: num(where, 'spin', opts.spin, 0),
        color: color(where, opts.color, 'snow'), ...(opts.seat ? { seat: seatOf(where, opts.seat) } : {}),
      }, opts));
    },
    marker(id, x, z, r, opts = {}) {
      const where = `v.marker('${id}')`;
      add(where, flags({
        id: String(id), kind: 'marker',
        x: num(where, 'x', x), y: num(where, 'y', opts.y, 0), z: num(where, 'z', z),
        r: num(where, 'r', r), color: color(where, opts.color, 'gold'),
        ...(opts.seat ? { seat: seatOf(where, opts.seat) } : {}),
      }, opts));
    },
    path(id, points, opts = {}) {
      const where = `v.path('${id}')`;
      if (!Array.isArray(points) || points.length < 2) fail(where, 'give at least 2 points, [[x, z], ...]');
      if (points.length > MAX_PATH_POINTS) fail(where, `at most ${MAX_PATH_POINTS} points`);
      const pts = points.map((p, i) => {
        const x = Array.isArray(p) ? p[0] : p && p.x;
        const z = Array.isArray(p) ? p[1] : p && p.z;
        return [num(where, `point ${i} x`, x), num(where, `point ${i} z`, z)];
      });
      const first = pts[0];
      const e = {
        id: String(id), kind: 'path',
        x: first[0], y: num(where, 'y', opts.y, 0), z: first[1],
        w: num(where, 'width', opts.width, 1),
        color: color(where, opts.color, 'stone'), points: pts,
        ...(opts.seat ? { seat: seatOf(where, opts.seat) } : {}),
      };
      if (opts.rails) e.rails = true;
      add(where, flags(e, opts));
    },
    water() {
      stage.water = true;
    },
    ground(kind = 'grass') {
      if (!GROUNDS.includes(kind)) fail('v.ground', `unknown ground '${kind}'; use one of ${GROUNDS.join(', ')}`);
      stage.ground = kind;
    },
    camera: {
      frame(halfX, halfZ, pitch = 55, at = {}) {
        camera = {
          half_x: num('v.camera.frame', 'halfX', halfX), half_z: num('v.camera.frame', 'halfZ', halfZ),
          pitch: clamp(num('v.camera.frame', 'pitch', pitch), 20, 90),
          x: num('v.camera.frame', 'x', at.x, 0), z: num('v.camera.frame', 'z', at.z, 0), follow: null,
        };
      },
      follow(seat, { half = 8, pitch = 50, viewer = false } = {}) {
        camera = {
          half_x: num('v.camera.follow', 'half', half), half_z: num('v.camera.follow', 'half', half),
          pitch: clamp(num('v.camera.follow', 'pitch', pitch), 20, 90), x: 0, z: 0,
          follow: seatOf('v.camera.follow', seat),
        };
        if (viewer) camera.viewer = true;
      },
      eyes({ halfX = 10, halfZ = 10, pitch = 55, x = 0, z = 0, follow = null } = {}) {
        camera = {
          half_x: num('v.camera.eyes', 'halfX', halfX), half_z: num('v.camera.eyes', 'halfZ', halfZ),
          pitch: clamp(num('v.camera.eyes', 'pitch', pitch), 20, 90),
          x: num('v.camera.eyes', 'x', x), z: num('v.camera.eyes', 'z', z),
          follow: follow === null || follow === undefined ? null : seatOf('v.camera.eyes', follow),
          eyes: true,
        };
      },
    },
    hud(h = {}) {
      const scores = Array.isArray(h.scores) ? h.scores.slice(0, MAX_SEATS).map((s) => {
        const out = { seat: seatOf('v.hud scores', s.seat) };
        if (s.score !== undefined && s.score !== null) out.score = num('v.hud scores', 'score', s.score);
        if (s.up !== undefined && s.up !== null) out.up = !!s.up;
        const label = text('v.hud scores label', s.label, 24);
        if (label !== null) out.label = label;
        return out;
      }) : [];
      let meter = null;
      if (h.meter) {
        meter = {
          label: text('v.hud meter', h.meter.label, 40) || '',
          value: clamp(num('v.hud meter', 'value', h.meter.value), 0, 1),
          color: color('v.hud meter', h.meter.color, 'gold'),
        };
      }
      hud = {
        objective: text('v.hud objective', h.objective, 120),
        alert: text('v.hud alert', h.alert, 80),
        timer: h.timer === undefined || h.timer === null ? null : Math.max(0, num('v.hud timer', 'timer', h.timer)),
        scores,
        meter,
      };
      if (Array.isArray(h.notes) && h.notes.length) {
        hud.notes = h.notes.slice(0, MAX_SEATS).map((note) => ({
          seat: seatOf('v.hud notes', note.seat),
          text: text('v.hud notes', note.text, 120) || '',
        }));
      }
      if (h.choices) {
        const c = h.choices;
        if (!Array.isArray(c.options) || c.options.length < 2 || c.options.length > MAX_CHOICES)
          fail('v.hud choices', `give 2 to ${MAX_CHOICES} options`);
        const answer = c.answer === undefined || c.answer === null ? null : c.answer;
        if (answer !== null && (!Number.isInteger(answer) || answer < 0 || answer >= c.options.length))
          fail('v.hud choices', 'answer is the index of the right option, or null');
        if (!Number.isInteger(c.id) || c.id < 0) fail('v.hud choices', 'id is a whole number; change it for each new question');
        hud.choices = {
          id: c.id,
          prompt: text('v.hud choices prompt', c.prompt, 160) || '',
          options: c.options.map((o) => text('v.hud choices option', o, 60) || ''),
          open: c.open !== false,
          ...(answer !== null ? { answer } : {}),
        };
      }
    },
    sound(name) {
      if (!SOUNDS.includes(name)) fail('v.sound', `unknown sound '${name}'; use one of ${SOUNDS.join(', ')}`);
      if (effects.length < 32) effects.push({ kind: 'sound', name });
    },
    burst(x, z, c = 'gold', y) {
      if (effects.length >= 32) return;
      const e = { kind: 'burst', x: num('v.burst', 'x', x), z: num('v.burst', 'z', z), color: color('v.burst', c, 'gold') };
      if (y !== undefined && y !== null) e.y = num('v.burst', 'y', y);
      effects.push(e);
    },
    shot(from, to, { color: c = 'gold', seconds = 0.2, drop = 0 } = {}) {
      if (effects.length >= 32) return;
      const where = 'v.shot';
      if (!from || !to) fail(where, 'pass from and to as {x, y, z}');
      effects.push({
        kind: 'shot',
        x: num(where, 'from x', from.x), y: num(where, 'from y', from.y, 0), z: num(where, 'from z', from.z),
        x2: num(where, 'to x', to.x), y2: num(where, 'to y', to.y, 0), z2: num(where, 'to z', to.z),
        seconds: clamp(num(where, 'seconds', seconds), 0, 5), drop: clamp(num(where, 'drop', drop), 0, 60),
        color: color(where, c, 'gold'),
      });
    },

    build() {
      return {
        n,
        t: round(t),
        stage: { ...stage },
        camera: camera || { half_x: 10, half_z: 10, pitch: 55, x: 0, z: 0, follow: null },
        hud,
        entities,
        effects,
      };
    },
  };
  return v;
}

// ------------------------------------------------------------- frames

const sameEntity = (a, b) => {
  for (const k in a) if (a[k] !== b[k]) return false;
  for (const k in b) if (!(k in a)) return false;
  return true;
};

/**
 * The delta that turns frame `prev` into frame `next` (both full scene
 * frames), or a full delta when `prev` is null. See FrameDelta in scene.ts.
 */
export function diffFrame(prev, next) {
  if (!prev) return { n: next.n, t: next.t, base: null, stage: next.stage, camera: next.camera, hud: next.hud, set: next.entities, del: [], effects: next.effects };
  const before = new Map(prev.entities.map((e) => [e.id, e]));
  const set = [];
  for (const e of next.entities) {
    const old = before.get(e.id);
    before.delete(e.id);
    if (!old || !sameEntity(old, e)) set.push(e);
  }
  return { n: next.n, t: next.t, base: prev.n, stage: next.stage, camera: next.camera, hud: next.hud, set, del: [...before.keys()], effects: next.effects };
}

/**
 * Applies a delta to the frame the client holds and returns the new full
 * frame. Returns null when the delta is based on a frame the client does not
 * have; the client then waits for the next full frame.
 */
export function applyFrame(prev, delta) {
  if (delta.base !== null && delta.base !== undefined) {
    if (!prev || prev.n !== delta.base) return null;
  }
  const map = new Map(delta.base === null || delta.base === undefined ? [] : prev.entities.map((e) => [e.id, e]));
  for (const id of delta.del) map.delete(id);
  for (const e of delta.set) map.set(e.id, e);
  return { n: delta.n, t: delta.t, stage: delta.stage, camera: delta.camera, hud: delta.hud, entities: [...map.values()], effects: delta.effects };
}
