import { defineGame, clamp, look, turnTo, solid, walk, rayBox, rayUpright, castRay, canSee, solidIndex } from '@tawks/made-kit';

const ARENA_HALF = 26;
const ROUND_SECONDS = 25;
const BREAK_SECONDS = 2.5;
const WINS = 4;
const SIDES = ['Red', 'Blue'];
const SIDE_COLORS = ['red', 'blue'];
const SPAWNS = [[-22, -22], [22, 22], [22, -22], [-22, 22], [0, -23], [0, 23], [-14, -23], [14, 23]];

/** Mirrored speedball lanes with inflatable bunkers and open flanks. */
function layout() {
  const blocks = [block(0, 0, 1.8, 1.8, 2.2, 0, 'square')];
  for (const sign of [-1, 1]) {
    blocks.push(block(0, sign * 9.5, 2.8, 0.9, 1.5, 0, 'brick'));
    for (const wing of [-1, 1]) {
      blocks.push(block(wing * 9, sign * 6, 1.1, 2.5, 2, 0, 'brick'));
      blocks.push(block(wing * 16.5, sign * 13, 1.6, 1.6, 1.65, 0, 'round'));
      blocks.push(block(wing * 9.5, sign * 19.5, 2.1, 0.85, 1.4, 0, 'brick'));
      blocks.push(block(wing * 20.5, sign * 2, 0.8, 2.6, 1.8, 0, 'brick'));
    }
  }
  return blocks;
}

const arenas = new Map();
function arenaOf(game) {
  if (!arenas.has(game.size)) {
    const size = game.size;
    arenas.set(size, { blocks: stretch(layout(), size), spawns: spread(SPAWNS, size), halfX: ARENA_HALF * size, halfZ: ARENA_HALF * size, range: 60 * size });
  }
  return arenas.get(game.size);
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
    name: 'Paint Blasters',
    players: [2, 8],
    controls: 'first_person',
    seconds: 200,
    goal: 'Splat everyone on the other team with your paint blaster',
    win: 'The first team to win four rounds takes the match',
    lose: 'One paintball and you are out until the next round',
    rules: 'First person speedball, Red against Blue. One paintball takes a player out for the round; a round ends when a side is wiped out or after 25 seconds, when the side with more players standing wins it. Paintballs drop over distance, so aim a little high far away. Jump and crouch at once to dive.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    const game = {
      size: crowd(n),
      fighters: [],
      teams: {},
      brains: {},
      damage: MAX_HP,
      respawnSeconds: null,
      playerDamage: true,
      gravity: PAINTBALL_GRAVITY,
      moves: true,
      dives: true,
      series: { round: 1, wins: [0, 0], left: ROUND_SECONDS, pause: 0, last: null },
      placed: false,
    };
    const arena = arenaOf(game);
    ctx.seats.forEach((s, i) => {
      const [x, z] = arena.spawns[i % arena.spawns.length];
      game.fighters.push(fighter(s.seat, x, z, s.body));
      game.teams[s.seat] = i % 2;
    });
    return game;
  },

  tick(game, ctx) {
    if (game.placed) return;
    const arena = arenaOf(game);
    const series = game.series;
    if (series.pause > 0) {
      series.pause -= ctx.dt;
      if (series.pause <= 0) nextRound(game, arena, ctx);
      return;
    }
    stepFighters(game, arena, ctx);
    series.left = Math.max(0, series.left - ctx.dt);
    const tally = (team) => game.fighters.filter((f) => game.teams[f.seat] === team).reduce(([up, hp], f) => [up + (f.hp > 0 ? 1 : 0), hp + Math.max(0, f.hp)], [0, 0]);
    const a = tally(0);
    const b = tally(1);
    if (a[0] > 0 && b[0] > 0 && series.left > 0) return;
    const better = (p, q) => p[0] - q[0] || p[1] - q[1];
    const winner =
      better(a, b) > 0 ? 0 : better(b, a) > 0 ? 1 : series.wins[0] < series.wins[1] ? 0 : series.wins[1] < series.wins[0] ? 1 : (series.round - 1) % 2;
    series.wins[winner] += 1;
    series.last = winner;
    ctx.emit({ kind: 'round_end', winner });
    if (series.wins[winner] >= WINS) {
      game.placed = true;
      const side = (team) => game.fighters.filter((f) => (game.teams[f.seat] === team) === (team === winner)).map((f) => f.seat);
      ctx.end([side(winner), game.fighters.filter((f) => game.teams[f.seat] !== winner).map((f) => f.seat)].filter((g) => g.length));
    } else series.pause = BREAK_SECONDS;
  },

  bot(game, seat, ctx) {
    if (game.placed || game.series.pause > 0) return {};
    return fightingBot(game, arenaOf(game), seat, ctx);
  },

  view(game, v) {
    const arena = arenaOf(game);
    const series = game.series;
    drawArena(v, game, arena, { ground: 'sand', teamColors: SIDE_COLORS });
    const [red, blue] = series.wins;
    v.hud({
      objective: `Round ${series.round}: splat the other team. First to ${WINS} rounds wins`,
      alert: series.pause > 0 && series.last !== null ? `${SIDES[series.last]} takes round ${series.round}` : null,
      timer: series.left,
      scores: game.fighters.map((f) => ({ seat: f.seat, up: f.hp > 0, score: f.kills, label: `${SIDES[game.teams[f.seat]]}, ${f.kills} splats` })),
      notes: game.fighters.map((f) => ({ seat: f.seat, text: `You are on ${SIDES[game.teams[f.seat]]}. Rounds: Red ${red}, Blue ${blue}` })),
    });
  },

  effect(e, v) {
    if (e.kind === 'round_end') v.sound('bell');
    else paintEffect(e, v, (shot) => (shot.team === null ? 'pink' : SIDE_COLORS[shot.team]));
  },
});

function nextRound(game, arena, ctx) {
  const series = game.series;
  series.round += 1;
  series.left = ROUND_SECONDS;
  series.pause = 0;
  game.fighters.forEach((f, i) => {
    const [x, z] = arena.spawns[i % arena.spawns.length];
    const fresh = fighter(f.seat, x, z, { radius: f.radius, speed: f.pace, mass: f.mass });
    Object.assign(f, fresh, { kills: f.kills, deaths: f.deaths });
  });
  game.brains = {};
  ctx.emit({ kind: 'round_start', round: series.round });
}
