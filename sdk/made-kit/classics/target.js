import { defineGame, clamp, look, turnTo, solid, walk, rayBox, rayUpright, castRay, canSee, solidIndex } from '@tawks/made-kit';

const SECONDS = 60;
const WALL_Z = -31.58;
const ROWS = [0.9, 2.05, 3.2];
const COLUMNS = [-2, 0, 2];
const HIT_RADIUS = 0.62;

const laneCentres = (n) => Array.from({ length: n }, (_, i) => i * 7 - (Math.max(1, n) - 1) * 3.5);

/** A long shooting range with one fully divided lane per player. It never grows: every player already has a lane. */
const arenas = new Map();
function arenaOf(game) {
  const n = game.fighters.length;
  if (!arenas.has(n)) {
    const lanes = laneCentres(n);
    const halfX = Math.max(8, n * 3.5 + 1);
    const blocks = [];
    for (let i = 1; i < lanes.length; i++) blocks.push(block((lanes[i - 1] + lanes[i]) / 2, -1.5, 0.18, 33, 3.8, 0, 'lane'));
    blocks.push(block(0, -32.2, halfX - 0.45, 0.55, 4, 0, 'wall'));
    arenas.set(n, { blocks, spawns: lanes.map((x) => [x, 27]), halfX, halfZ: 36, range: 60 });
  }
  return arenas.get(n);
}
// ---------------------------------------------------------------- the blaster
// Running, jumping, paintballs and bots shared by the paint games. Yaws are
// the kit's: 0 faces +z, and angle(a, b) faces from a to b.

const MAX_HP = 150;
const FIRE_COOLDOWN = 0.22;
/** Holding the trigger fires this often. */
const FIRE_REPEAT = 0.28;
const PAINTBALL_SPEED = 48;
const PAINTBALL_GRAVITY = 9.8;
const SHOT_RANGE = 60;
const PLAYER_RADIUS = 0.45;
const PLAYER_HEIGHT = 1.7;
const EYE_HEIGHT = 1.45;
const CROUCH_HEIGHT = 1.15;
const CROUCH_EYE = 0.95;
const MAX_PITCH = 1.4;

const crowd = (n) => Math.sqrt(Math.max(n, 4) / 4);
const facingCentre = (x, z) => Math.atan2(-x, -z);
const r3 = (n) => Math.round(n * 1000) / 1000;
const block = (x, z, hx, hz, top, bottom = 0, kind = 'wall') => ({ ...solid(x, z, hx * 2, hz * 2, { y: bottom, h: top - bottom }), kind });
const stretch = (blocks, size) => blocks.map((b) => ({ ...b, x: b.x * size, z: b.z * size, w: b.w * size, d: b.d * size }));
const spread = (spots, size) => spots.map(([x, z]) => [x * size, z * size]);

/** A bot's knobs, read off its skill as every Tawkathon game does. */
const skillOf = (level) => ({
  level,
  aimError: 0.03 + (1 - level) * 0.42,
  reaction: 0.12 + (1 - level) * 0.85,
  hesitation: (1 - level) * 0.55,
  tracking: 2 + level * 6,
});

function fighter(seat, x, z, body) {
  return {
    seat, x, y: 0, z, vx: 0, vy: 0, vz: 0, yaw: facingCentre(x, z), pitch: 0, hp: MAX_HP, kills: 0, deaths: 0,
    ground: true, cooldown: 0, lastShot: -1, respawn: 0, crouch: false, dive: 0, diveCd: 0, diveHeld: false, downAt: null,
    radius: body.radius, pace: body.speed, mass: body.mass,
  };
}

const alive = (f) => f.hp > 0;
const height = (f) => (f.crouch ? CROUCH_HEIGHT : PLAYER_HEIGHT);
const eyeOf = (f) => ({ x: f.x, y: f.y + (f.crouch ? CROUCH_EYE : EYE_HEIGHT), z: f.z });
const bounds = (arena) => ({ w: arena.halfX * 2, d: arena.halfZ * 2 });
/** The arena's blocks as a grid, built once beside it, so only nearby ones are tested. */
const solidsOf = (arena) => (arena.index ??= solidIndex(arena.blocks));

function moveFighter(f, input, dt, arena) {
  if (input.look) {
    f.yaw = input.look.yaw;
    f.pitch = clamp(input.look.pitch, -MAX_PITCH, MAX_PITCH);
  }
  const diving = f.dive > 0;
  const crouching = (input.held('crouch') || diving) && f.ground;
  f.crouch = crouching;
  let move = input.move;
  if (diving) {
    f.vx = Math.sin(f.yaw) * 12.5;
    f.vz = Math.cos(f.yaw) * 12.5;
    move = { x: 0, z: 0 };
  }
  const delta = (f.radius - 1) / 0.22;
  walk(f, move, dt, {
    solids: solidsOf(arena),
    bounds: bounds(arena),
    speed: 7 * f.pace,
    accel: 60 * (1 - delta * 0.22),
    friction: 8 * clamp(2 - f.mass, 0.7, 1.2),
    jump: input.held('jump') && !diving,
    crouch: crouching || diving,
    r: PLAYER_RADIUS,
  });
}

/** Where along a shot's travel its track across the floor is over a box: [from, to], or null. */
function overFloor(o, dir, x, z, hw, hd, range) {
  let near = 0;
  let far = range;
  for (const [p, d, lo, hi] of [[o.x, dir.x, x - hw, x + hw], [o.z, dir.z, z - hd, z + hd]]) {
    if (Math.abs(d) < 1e-6) {
      if (p < lo || p > hi) return null;
      continue;
    }
    let t0 = (lo - p) / d;
    let t1 = (hi - p) / d;
    if (t0 > t1) [t0, t1] = [t1, t0];
    near = Math.max(near, t0);
    far = Math.min(far, t1);
    if (near > far) return null;
  }
  return [near, far];
}

/**
 * Sweeps short straight pieces along the paintball's falling path, testing
 * each piece only against what lies under its stretch of the shot; the point
 * it stops at is the one every client draws it flying to.
 */
function paintballPath(game, arena, shooter, o, dir) {
  const range = arena.range;
  const gravity = game.gravity ?? 0;
  const at = (travel) => {
    const s = travel / PAINTBALL_SPEED;
    return { x: o.x + dir.x * travel, y: o.y + dir.y * travel - 0.5 * gravity * s * s, z: o.z + dir.z * travel };
  };
  const blocks = [];
  const flat = Math.hypot(dir.x, dir.z) || 1;
  for (const b of solidsOf(arena).ray(o.x, o.z, dir.x / flat, dir.z / flat, range * flat)) {
    const span = overFloor(o, dir, b.x, b.z, b.w / 2 + 0.05, b.d / 2 + 0.05, range);
    if (span) blocks.push([span, b]);
  }
  const rivals = [];
  for (const f of game.fighters) {
    if (f.seat === shooter.seat || !alive(f) || (game.teams && game.teams[shooter.seat] === game.teams[f.seat])) continue;
    const r = PLAYER_RADIUS * f.radius + 0.05;
    const span = overFloor(o, dir, f.x, f.z, r, r, range);
    if (span) rivals.push([span, f]);
  }
  const edge = bounds(arena);
  let travel = 0;
  while (travel < range) {
    const next = Math.min(range, travel + 0.5);
    const a = at(travel);
    const b = at(next);
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const dz = b.z - a.z;
    const length = Math.hypot(dx, dy, dz);
    const ray = { x: dx / length, y: dy / length, z: dz / length };
    const here = [];
    for (const [[lo, hi], s] of blocks) if (hi >= travel && lo <= next) here.push(s);
    const wall = Math.min(length, castRay(a, ray, { solids: here, bounds: edge, range: length + 1 }));
    if (game.playerDamage) {
      let hit = null;
      for (const [[lo, hi], f] of rivals) {
        if (hi < travel || lo > next) continue;
        const t = rayUpright(a, ray, { x: f.x, y: f.y, z: f.z, r: PLAYER_RADIUS * f.radius, h: height(f) });
        if (t !== null && t <= wall && (!hit || t < hit.t)) hit = { seat: f.seat, t };
      }
      if (hit) {
        const k = hit.t / length;
        return { hit: hit.seat, to: { x: a.x + dx * k, y: a.y + dy * k, z: a.z + dz * k }, flight: (travel + (next - travel) * k) / PAINTBALL_SPEED };
      }
    }
    if (wall < length - 0.0001) {
      const k = wall / length;
      return { hit: null, to: { x: a.x + dx * k, y: a.y + dy * k, z: a.z + dz * k }, flight: (travel + (next - travel) * k) / PAINTBALL_SPEED };
    }
    travel = next;
  }
  return { hit: null, to: at(range), flight: range / PAINTBALL_SPEED };
}

/** Casts a straight ray against arena cover, bounds and rivals when gravity is off. */
function straightPath(game, arena, shooter, o, dir) {
  const wall = castRay(o, dir, { solids: solidsOf(arena), bounds: bounds(arena), range: arena.range });
  let hit = null;
  if (game.playerDamage) {
    for (const f of game.fighters) {
      if (f.seat === shooter.seat || !alive(f) || (game.teams && game.teams[shooter.seat] === game.teams[f.seat])) continue;
      const t = rayUpright(o, dir, { x: f.x, y: f.y, z: f.z, r: PLAYER_RADIUS * f.radius, h: height(f) });
      if (t !== null && t <= wall && (!hit || t < hit.t)) hit = { seat: f.seat, t };
    }
  }
  const d = hit ? hit.t : wall;
  return { hit: hit ? hit.seat : null, to: { x: o.x + dir.x * d, y: o.y + dir.y * d, z: o.z + dir.z * d }, flight: d / PAINTBALL_SPEED, straight: true };
}

function fire(game, arena, shooter, ctx) {
  const o = eyeOf(shooter);
  const dir = look(shooter.yaw, shooter.pitch);
  const gravity = game.gravity ?? 0;
  const path = gravity > 0 ? paintballPath(game, arena, shooter, o, dir) : straightPath(game, arena, shooter, o, dir);
  const shot = {
    kind: 'shot', seat: shooter.seat, from: { x: r3(o.x), y: r3(o.y), z: r3(o.z) }, to: { x: r3(path.to.x), y: r3(path.to.y), z: r3(path.to.z) },
    flight: r3(path.flight), drop: path.straight ? 0 : gravity, hit: path.hit !== null, team: game.teams ? game.teams[shooter.seat] : null,
  };
  ctx.emit(shot);
  if (path.hit === null) return shot;
  const target = game.fighters.find((f) => f.seat === path.hit);
  if (game.harmless) {
    ctx.emit({ kind: 'splat', seat: target.seat, by: shooter.seat, x: shot.to.x, y: shot.to.y, z: shot.to.z, down: false, harmless: true });
    return shot;
  }
  target.hp -= game.damage;
  let down = false;
  if (target.hp <= 0) {
    target.hp = 0;
    target.deaths += 1;
    // Rounds without respawns keep the fallen down for good.
    target.respawn = game.respawnSeconds ?? 1e9;
    target.vx = 0;
    target.vz = 0;
    target.downAt = ctx.time;
    down = true;
    shooter.kills += 1;
  }
  ctx.emit({ kind: 'splat', seat: target.seat, by: shooter.seat, x: shot.to.x, y: shot.to.y, z: shot.to.z, down });
  return shot;
}

/** Moves, fires and respawns every fighter for one tick. Returns the shots fired. */
function stepFighters(game, arena, ctx) {
  const dt = ctx.dt;
  const shots = [];
  for (const f of game.fighters) {
    const input = ctx.input(f.seat);
    f.cooldown = Math.max(0, f.cooldown - dt);
    f.diveCd = Math.max(0, f.diveCd - dt);
    f.dive = Math.max(0, f.dive - dt);
    const diveNow = input.held('jump') && input.held('crouch');
    if (game.dives && diveNow && !f.diveHeld && f.diveCd <= 0 && alive(f) && f.ground) {
      f.dive = 0.38;
      f.diveCd = 3;
      ctx.emit({ kind: 'dive', seat: f.seat });
    }
    f.diveHeld = diveNow;
    if (!alive(f)) {
      f.respawn -= dt;
      if (input.look) {
        f.yaw = input.look.yaw;
        f.pitch = clamp(input.look.pitch, -MAX_PITCH, MAX_PITCH);
      }
      if (f.respawn <= 0) {
        const [x, z] = respawnSpot(game, arena, f.seat);
        Object.assign(f, { x, z, y: 0, vx: 0, vy: 0, vz: 0, yaw: facingCentre(x, z), pitch: 0, hp: MAX_HP, ground: true, downAt: null });
        ctx.emit({ kind: 'respawn', seat: f.seat });
      }
      continue;
    }
    if (game.moves) moveFighter(f, input, dt, arena);
    else {
      if (input.look) {
        f.yaw = input.look.yaw;
        f.pitch = clamp(input.look.pitch, -MAX_PITCH, MAX_PITCH);
      }
      f.vx = 0;
      f.vy = 0;
      f.vz = 0;
    }
    const trigger = input.pressed('action') || (input.held('action') && ctx.time - f.lastShot >= FIRE_REPEAT);
    if (trigger && f.cooldown <= 0) {
      f.cooldown = FIRE_COOLDOWN;
      f.lastShot = ctx.time;
      shots.push(fire(game, arena, f, ctx));
    }
  }
  return shots;
}

/** The spawn furthest from everyone still standing. */
function respawnSpot(game, arena, seat) {
  const live = game.fighters.filter((f) => f.seat !== seat && alive(f));
  let best = arena.spawns[0];
  let bestScore = -1;
  for (const p of arena.spawns) {
    const score = live.reduce((m, f) => Math.min(m, (f.x - p[0]) ** 2 + (f.z - p[1]) ** 2), Infinity);
    if (score >= bestScore) {
      bestScore = score;
      best = p;
    }
  }
  return best;
}

const seesRival = (arena, from, to) => canSee(eyeOf(from), { x: to.x, y: to.y + height(to) * 0.6, z: to.z }, { solids: solidsOf(arena), bounds: bounds(arena) });

/** Picks a rival now and then, swings its aim onto them and circles while shooting. */
function fightingBot(game, arena, seat, ctx) {
  const me = game.fighters.find((f) => f.seat === seat);
  const brain = (game.brains[seat] ??= { target: null, think: 0.3, saw: 0, strafe: 0, err: [0, 0] });
  const skill = skillOf(ctx.skill(seat));
  const dt = ctx.dt;
  brain.think -= dt;
  const rival = (f) => f.seat !== seat && alive(f) && !(game.teams && game.teams[seat] === game.teams[f.seat]);
  if (brain.think <= 0) {
    brain.think = 0.4 + ctx.rand() * 0.7;
    brain.strafe = [-1, 0, 1][Math.floor(ctx.rand() * 3)];
    const wobble = skill.aimError;
    brain.err = [(ctx.rand() * 2 - 1) * wobble, (ctx.rand() * 2 - 1) * wobble * 0.5];
    let pick = null;
    let best = Infinity;
    for (const f of game.fighters) {
      if (!rival(f)) continue;
      const score = Math.hypot(f.x - me.x, f.z - me.z) * (seesRival(arena, me, f) ? 1 : 2.5);
      if (score < best) {
        best = score;
        pick = f.seat;
      }
    }
    brain.target = pick;
  }
  const out = { look: { yaw: me.yaw, pitch: me.pitch }, move: { x: 0, z: -0.6 } };
  const target = game.fighters.find((f) => f.seat === brain.target && alive(f));
  if (!target) {
    out.look.yaw = me.yaw + 0.6 * dt;
    return out;
  }
  const dx = target.x - me.x;
  const dz = target.z - me.z;
  const distance = Math.max(0.01, Math.hypot(dx, dz));
  const visible = alive(me) && seesRival(arena, me, target);
  const wantYaw = Math.atan2(dx, dz) + brain.err[0];
  const gravity = game.gravity ?? 0;
  const flight = distance / PAINTBALL_SPEED;
  const rise = target.y + PLAYER_HEIGHT * 0.55 - (me.y + EYE_HEIGHT) + 0.5 * gravity * flight * flight;
  const wantPitch = Math.atan(rise / distance) + brain.err[1];
  const k = Math.min(1, skill.tracking * dt);
  out.look.yaw = me.yaw + turnTo(me.yaw, wantYaw) * k;
  out.look.pitch = me.pitch + (wantPitch - me.pitch) * k;
  const facing = (Math.sin(out.look.yaw) * dx + Math.cos(out.look.yaw) * dz) / distance;
  brain.saw = visible ? brain.saw + dt : 0;
  if (visible && facing > 0.985 && brain.saw > skill.reaction) out.action = ctx.rand() >= skill.hesitation;
  // Close the gap, then circle while shooting.
  const toward = distance > 11 ? 1 : distance < 4 ? -0.6 : 0;
  out.move = { x: brain.strafe * (visible ? 0.9 : 0.3), z: -toward };
  const l = Math.hypot(out.move.x, out.move.z);
  if (l > 1) out.move = { x: out.move.x / l, z: out.move.z / l };
  return out;
}

const blockColor = (kind) =>
  ({ square: 'blue', brick: 'orange', round: 'yellow', earth: 'grass', step: 'wood', rock: 'stone', wood: 'wood', log: 'wood', trunk: 'wood', leaves: 'green', crate: 'orange', site: 'stone', lane: 'stone', wall: 'light' })[kind] ?? 'stone';

/** The arena: its blocks, a low wall round the edge and every fighter. */
function drawArena(v, game, arena, { ground = 'grass', teamColors = null } = {}) {
  v.ground(ground);
  v.camera.eyes({ halfX: arena.halfX + 1, halfZ: arena.halfZ + 1, pitch: 62 });
  arena.blocks.forEach((b, i) => v.box(`k${i}`, b.x, b.z, b.w, b.d, { y: b.y, h: b.h, color: blockColor(b.kind) }));
  const hx = arena.halfX;
  const hz = arena.halfZ;
  v.box('edge-n', 0, -hz - 0.25, hx * 2 + 1, 0.5, { h: 1.2, color: 'dark' });
  v.box('edge-s', 0, hz + 0.25, hx * 2 + 1, 0.5, { h: 1.2, color: 'dark' });
  v.box('edge-w', -hx - 0.25, 0, 0.5, hz * 2, { h: 1.2, color: 'dark' });
  v.box('edge-e', hx + 0.25, 0, 0.5, hz * 2, { h: 1.2, color: 'dark' });
  for (const f of game.fighters) {
    const down = !alive(f);
    const pose = down ? 'sad' : f.dive > 0 ? 'ride' : f.crouch ? 'sit' : 'idle';
    v.player(f.seat, { x: f.x, z: f.z, r: PLAYER_RADIUS * f.radius, yaw: f.yaw }, {
      y: f.y, pose, eye: f.crouch ? CROUCH_EYE : EYE_HEIGHT, hidden: down && v.time - (f.downAt ?? 0) > 1.2,
    });
    if (teamColors && !down) v.marker(`team${f.seat}`, f.x, f.z, 0.7, { y: f.y, color: teamColors[game.teams[f.seat]] });
  }
}

function paintEffect(e, v, colorOf) {
  if (e.kind === 'shot') v.shot(e.from, e.to, { seconds: e.flight, drop: e.drop, color: colorOf(e) });
  else if (e.kind === 'splat') {
    v.sound(e.down ? 'lose' : e.harmless ? 'blocked' : 'hit');
    v.burst(e.x, e.z, 'pink', e.y);
  } else if (e.kind === 'dive') v.sound('bump');
  else if (e.kind === 'respawn') v.sound('power');
}

export default defineGame({
  meta: {
    name: 'Target Frenzy',
    players: [2, 8],
    controls: 'first_person',
    seconds: SECONDS,
    goal: 'Hit the light on your lane wall before anyone else hits theirs',
    win: 'Most points after a minute wins',
    unused: ['up', 'down', 'left', 'right'],
    rules: 'Everyone stands at the end of their own lane facing a wall of nine targets. One lights up on every wall at once: hit yours fast. The faster the hit, the more it scores: up to 1000, never under 100. A new light comes up once every one is hit, or after three seconds.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    const lanes = laneCentres(n);
    const first = Math.floor(ctx.rand() * 9);
    const game = {
      fighters: [],
      teams: null,
      brains: {},
      damage: 0,
      respawnSeconds: null,
      playerDamage: false,
      gravity: 0,
      moves: false,
      dives: false,
      time: 0,
      lanes: {},
      lit: {},
      upAt: null,
      scores: {},
      phases: {},
      slot: first,
      shownAt: 0,
      expiresAt: 3,
      placed: false,
    };
    ctx.seats.forEach((s, lane) => {
      const f = fighter(s.seat, lanes[lane], 27, s.body);
      f.yaw = Math.PI;
      game.fighters.push(f);
      game.scores[s.seat] = 0;
      game.phases[s.seat] = ctx.rand() * Math.PI * 2;
      game.lanes[s.seat] = lanes[lane];
      game.lit[s.seat] = true;
    });
    return game;
  },

  tick(game, ctx) {
    if (game.placed) return;
    game.time += ctx.dt;
    raiseTargets(game, ctx);
    const shots = stepFighters(game, arenaOf(game), ctx);
    for (const shot of shots) scoreShot(game, shot, ctx);
    if (game.time < SECONDS) return;
    game.placed = true;
    const order = game.fighters.map((f) => f.seat).sort((a, b) => game.scores[b] - game.scores[a] || a - b);
    const groups = [];
    for (const seat of order) {
      const last = groups[groups.length - 1];
      if (last && game.scores[last[0]] === game.scores[seat]) last.push(seat);
      else groups.push([seat]);
    }
    ctx.end(groups);
  },

  /** Party opponents, not an aim-bot benchmark: their aim drifts round the light, and each reacts at its own pace. */
  bot(game, seat, ctx) {
    if (game.placed) return {};
    const me = game.fighters.find((f) => f.seat === seat);
    const target = game.lit[seat] ? targetAt(game, seat, game.slot) : null;
    if (!target) return { look: { yaw: me.yaw, pitch: me.pitch } };
    const dx = target.x - me.x;
    const dz = target.z - me.z;
    const distance = Math.max(0.1, Math.hypot(dx, dz));
    const level = ctx.skill(seat);
    const phase = game.phases[seat];
    const wobble = Math.sin(game.time * 1.65 + phase) * (1.4 - level);
    const yaw = Math.atan2(dx, dz) + wobble * 0.006;
    const pitch = Math.atan((target.y - (me.y + 1.38)) / distance) + Math.cos(game.time * 1.07 + phase) * 0.004;
    const jitter = (Math.sin(phase) + 1) * 0.125 + Math.abs(Math.sin(phase + game.slot * 1.7)) * 0.2;
    const reaction = 0.12 + (1 - level) * 0.85;
    return { look: { yaw, pitch }, action: game.time - game.shownAt >= 0.15 + jitter + reaction * 0.55 };
  },

  view(game, v) {
    const arena = arenaOf(game);
    drawArena(v, game, arena, { ground: 'stone' });
    for (const f of game.fighters) {
      for (let slot = 0; slot < 9; slot++) {
        const t = targetAt(game, f.seat, slot);
        const up = slot === game.slot && game.lit[f.seat];
        const id = `${f.seat}-${slot}`;
        v.disc(`t${id}`, t.x, t.z + 0.4, 0.62, { y: t.y - 0.05, height: 0.1, color: up ? 'yellow' : 'dark' });
        v.ball(`g${id}`, t.x, t.z + 0.3, up ? 0.45 : 0.3, { y: t.y - (up ? 0.45 : 0.3), color: up ? 'lava' : 'stone' });
      }
    }
    const leader = Math.max(...Object.values(game.scores));
    v.hud({
      objective: 'Shoot the light on your own lane wall, fast',
      timer: Math.max(0, SECONDS - game.time),
      scores: game.fighters.map((f) => ({ seat: f.seat, score: game.scores[f.seat], label: `${game.scores[f.seat]}${game.scores[f.seat] === leader && leader > 0 ? ' lead' : ''}` })),
    });
  },

  effect(e, v) {
    if (e.kind === 'target_hit') {
      v.sound('coin');
      v.burst(e.x, e.z, 'yellow', e.y);
    } else if (e.kind === 'light') v.sound('tick');
    else paintEffect(e, v, () => 'pink');
  },
});

/** Where a seat's target in `slot` hangs on its lane wall: three rows of three. */
function targetAt(game, seat, slot) {
  return { x: game.lanes[seat] + COLUMNS[slot % 3], y: ROWS[Math.floor(slot / 3)], z: WALL_Z };
}

const anyLit = (game) => Object.values(game.lit).some(Boolean);

function queueRound(game, ctx) {
  let slot = Math.floor(ctx.rand() * 8);
  if (slot >= game.slot) slot += 1;
  game.slot = slot;
  for (const seat in game.lit) game.lit[seat] = false;
  game.upAt = game.time + 0.35 + ctx.rand() * 0.35;
  game.expiresAt = null;
}

function raiseTargets(game, ctx) {
  if (anyLit(game) && game.expiresAt !== null && game.time >= game.expiresAt) queueRound(game, ctx);
  if (game.upAt !== null && game.upAt <= game.time) {
    for (const seat in game.lit) game.lit[seat] = true;
    game.upAt = null;
    game.shownAt = game.time;
    game.expiresAt = game.time + 3;
    ctx.emit({ kind: 'light' });
  }
}

/** A shot scores when its straight path passes within reach of the shooter's own lit target. */
function scoreShot(game, shot, ctx) {
  if (!game.lit[shot.seat]) return;
  const d = { x: shot.to.x - shot.from.x, y: shot.to.y - shot.from.y, z: shot.to.z - shot.from.z };
  const l2 = d.x * d.x + d.y * d.y + d.z * d.z;
  if (l2 < 0.01) return;
  const t = targetAt(game, shot.seat, game.slot);
  const k = clamp(((t.x - shot.from.x) * d.x + (t.y - shot.from.y) * d.y + (t.z - shot.from.z) * d.z) / l2, 0, 1);
  const px = shot.from.x + d.x * k - t.x;
  const py = shot.from.y + d.y * k - t.y;
  const pz = shot.from.z + d.z * k - t.z;
  if (px * px + py * py + pz * pz >= HIT_RADIUS * HIT_RADIUS) return;
  game.lit[shot.seat] = false;
  const reaction = Math.max(0, game.time - game.shownAt);
  const points = Math.round(clamp(1000 - reaction * 350, 100, 1000));
  game.scores[shot.seat] += points;
  ctx.emit({ kind: 'target_hit', seat: shot.seat, x: t.x, y: t.y, z: t.z, points });
  if (!anyLit(game)) queueRound(game, ctx);
}
