import { defineGame, rankBy } from '@tawks/made-kit';

const YARD_HALF = 21;
const TANK_RADIUS = 1.05;
const DRIVE_SPEED = 6.2;
const REVERSE_SPEED = 3.4;
const HULL_TURN = 3.4;
const SHELL_SPEED = 17;
const SHELL_RADIUS = 0.3;
const SHELL_LIFE = 2.6;
const SHELL_BOUNCES = 2;
const RELOAD_S = 1.15;
const SHELLS_IN_FLIGHT = 2;
const WRECK_S = 3.2;
const SECONDS = 90;
// A moment after firing when your own shell cannot come back at you.
const OWN_SHELL_GRACE = 0.35;
const BACK_UP_S = 0.6;

const PI = Math.PI;
const wrap = (a) => {
  let x = a % (2 * PI);
  if (x > PI) x -= 2 * PI;
  if (x < -PI) x += 2 * PI;
  return x;
};
const muzzle = (yaw) => ({ x: Math.sin(yaw), z: Math.cos(yaw) });

/** The yard: solid blocks in the middle, breakable crates around them, spread out for a bigger crowd. */
function yard(size) {
  const crates = [{ x: 0, z: 0, half: 2.2, breakable: false }];
  for (const [sx, sz] of [[1, 1], [1, -1], [-1, 1], [-1, -1]]) {
    crates.push({ x: 9 * sx, z: 9 * sz, half: 1.8, breakable: false });
    crates.push({ x: 15 * sx, z: 4 * sz, half: 1.1, breakable: true });
    crates.push({ x: 4 * sx, z: 15 * sz, half: 1.1, breakable: true });
    crates.push({ x: 12.5 * sx, z: 12.5 * sz, half: 1.4, breakable: true });
    crates.push({ x: 6.5 * sx, z: 0.5 * sz, half: 0.9, breakable: true });
  }
  return crates.map((c) => ({ ...c, x: c.x * size, z: c.z * size, half: c.half * size, solid: true }));
}

function spawns(count, size) {
  const spots = [[-17, -17], [17, 17], [17, -17], [-17, 17], [0, -18.5], [0, 18.5]];
  // Six spots seat six; any more get the middle of the two side walls rather than doubling up.
  if (count > spots.length) spots.push([-18.5, 0], [18.5, 0]);
  return spots.map(([x, z]) => ({ x: x * size, z: z * size }));
}

const blocked = (state, x, z, r) => state.crates.some((c) => c.solid && Math.abs(x - c.x) <= c.half + r && Math.abs(z - c.z) <= c.half + r);

/** The first crate a shell fired from `from` at `to` would meet, or null for a clear shot. */
function firstBlock(state, from, to) {
  const dx = to.x - from.x;
  const dz = to.z - from.z;
  const steps = Math.ceil(Math.hypot(dx, dz) / 0.7);
  for (let i = 1; i < steps; i++) {
    const x = from.x + (dx * i) / steps;
    const z = from.z + (dz * i) / steps;
    const c = state.crates.find((k) => k.solid && Math.abs(x - k.x) <= k.half + SHELL_RADIUS && Math.abs(z - k.z) <= k.half + SHELL_RADIUS);
    if (c) return c;
  }
  return null;
}

export default defineGame({
  meta: {
    name: 'Tank Clash',
    players: [2, 8],
    controls: 'move_aim',
    seconds: SECONDS,
    goal: 'Wreck rival tanks with shells that bounce off the walls',
    win: 'The most wrecks when the horn goes wins',
    lose: 'One hit wrecks your tank until it rolls back out',
    rules: 'Drive with the keys or the stick: the hull swings round to the way you push, and pushing straight back reverses for a moment first. Aim the turret with the mouse or the right stick and press action to fire. Shells bounce twice off walls and solid blocks and smash wooden crates. One hit wrecks a tank, and it rolls back out a few seconds later.',
  },

  setup(ctx) {
    const size = Math.sqrt(Math.max(4, ctx.seats.length) / 4);
    const spots = spawns(ctx.seats.length, size);
    return {
      half: YARD_HALF * size,
      crates: yard(size),
      spots,
      shells: [],
      next: 0,
      brains: {},
      tanks: ctx.seats.map((s, i) => {
        const at = spots[i % spots.length];
        // Facing up or down the yard, toward the middle, so every key gets the hull moving quickly.
        const facing = Math.abs(at.z) > 1 ? (at.z > 0 ? PI : 0) : at.x > 0 ? -PI / 2 : PI / 2;
        return {
          seat: s.seat,
          x: at.x,
          z: at.z,
          r: TANK_RADIUS * s.body.radius,
          yaw: facing,
          turret: facing,
          speed: s.body.speed,
          reloadS: RELOAD_S / s.body.mass,
          reload: 0,
          backing: 0,
          wrecked: 0,
          kills: 0,
          deaths: 0,
        };
      }),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    for (const t of state.tanks) {
      const input = ctx.input(t.seat);
      t.reload = Math.max(0, t.reload - dt);
      if (t.wrecked > 0) {
        t.wrecked -= dt;
        if (t.wrecked <= 0) {
          // Roll back out at the spot furthest from every live rival.
          const live = state.tanks.filter((o) => o !== t && o.wrecked <= 0);
          let best = -1;
          for (const s of state.spots) {
            const room = live.reduce((m, o) => Math.min(m, (o.x - s.x) ** 2 + (o.z - s.z) ** 2), Infinity);
            if (room > best) {
              best = room;
              t.x = s.x;
              t.z = s.z;
            }
          }
          t.yaw = Math.abs(t.z) > 1 ? (t.z > 0 ? PI : 0) : t.x > 0 ? -PI / 2 : PI / 2;
          t.turret = t.yaw;
          t.wrecked = 0;
          t.reload = 0;
          ctx.emit({ kind: 'rollout' });
        }
        continue;
      }
      if (input.aim) t.turret = Math.atan2(input.aim.x - t.x, input.aim.z - t.z);
      const push = Math.min(1, Math.hypot(input.move.x, input.move.z));
      if (push < 0.08) t.backing = 0;
      else {
        // The hull swings around to the way you are pushing, then rolls.
        const want = Math.atan2(input.move.x, input.move.z);
        const turn = wrap(want - t.yaw);
        // Pushing the way the hull's back points backs straight up for a moment before it swings round.
        t.backing = Math.abs(turn) > 2.4 ? t.backing + dt : 0;
        if (t.backing === 0 || t.backing > BACK_UP_S) t.yaw += Math.min(HULL_TURN * t.speed * dt, Math.abs(turn)) * Math.sign(turn);
        const off = Math.abs(wrap(want - t.yaw));
        const speed = (off < 0.6 ? DRIVE_SPEED : off > 2.4 ? -REVERSE_SPEED : DRIVE_SPEED * 0.45) * t.speed;
        const nx = t.x + Math.sin(t.yaw) * speed * push * dt;
        const nz = t.z + Math.cos(t.yaw) * speed * push * dt;
        const edge = state.half - t.r;
        if (!blocked(state, nx, t.z, t.r) && Math.abs(nx) < edge) t.x = nx;
        if (!blocked(state, t.x, nz, t.r) && Math.abs(nz) < edge) t.z = nz;
      }
      if (input.held('action') && t.reload === 0 && state.shells.filter((s) => s.by === t.seat).length < SHELLS_IN_FLIGHT) {
        const m = muzzle(t.turret);
        state.shells.push({
          id: state.next++,
          by: t.seat,
          x: t.x + m.x * (t.r + 0.5),
          z: t.z + m.z * (t.r + 0.5),
          vx: m.x * SHELL_SPEED,
          vz: m.z * SHELL_SPEED,
          life: SHELL_LIFE,
          age: 0,
          bounces: 0,
        });
        t.reload = t.reloadS;
        ctx.emit({ kind: 'shell' });
      }
    }

    const spent = new Set();
    const wrecks = [];
    for (const s of state.shells) {
      const nx = s.x + s.vx * dt;
      const nz = s.z + s.vz * dt;
      // Walls and solid blocks turn a shell around until it runs out of bounces.
      let vx = s.vx;
      let vz = s.vz;
      let bounced = false;
      const edge = state.half - SHELL_RADIUS;
      if (Math.abs(nx) > edge) {
        vx = -vx;
        bounced = true;
      }
      if (Math.abs(nz) > edge) {
        vz = -vz;
        bounced = true;
      }
      const hit = state.crates.find((c) => c.solid && Math.abs(nx - c.x) <= c.half + SHELL_RADIUS && Math.abs(nz - c.z) <= c.half + SHELL_RADIUS);
      if (hit) {
        if (hit.breakable) {
          hit.solid = false;
          spent.add(s.id);
          ctx.emit({ kind: 'splinter', x: hit.x, z: hit.z });
          continue;
        }
        // Bounce off the face the shell came through.
        if (Math.abs(s.x - hit.x) > hit.half + SHELL_RADIUS - 0.05) vx = -vx;
        else vz = -vz;
        bounced = true;
      }
      if (bounced) {
        s.bounces += 1;
        s.vx = vx;
        s.vz = vz;
        ctx.emit({ kind: 'ricochet' });
        if (s.bounces > SHELL_BOUNCES) {
          spent.add(s.id);
          continue;
        }
      } else {
        s.x = nx;
        s.z = nz;
      }
      s.age += dt;
      s.life -= dt;
      if (s.life <= 0) {
        spent.add(s.id);
        continue;
      }
      const mark = state.tanks.find(
        (t) => t.wrecked <= 0 && (t.seat !== s.by || s.age > OWN_SHELL_GRACE) && Math.abs(t.x - s.x) <= SHELL_RADIUS + t.r && Math.abs(t.z - s.z) <= SHELL_RADIUS + t.r,
      );
      if (mark) {
        wrecks.push([mark, s.by, s.x, s.z]);
        spent.add(s.id);
      }
    }
    for (const [t, by, x, z] of wrecks) {
      if (t.wrecked > 0) continue;
      t.wrecked = WRECK_S;
      t.deaths += 1;
      if (t.seat !== by) state.tanks.find((o) => o.seat === by).kills += 1;
      ctx.emit({ kind: 'wreck', x, z });
    }
    state.shells = state.shells.filter((s) => !spent.has(s.id));

    if (ctx.time >= SECONDS) ctx.end(rankBy(state.tanks, (t) => t.kills * 1000 - t.deaths));
  },

  bot(state, seat, ctx) {
    const me = state.tanks.find((t) => t.seat === seat);
    if (me.wrecked > 0) return {};
    const level = ctx.skill(seat);
    const brain = state.brains[seat] || (state.brains[seat] = { think: 0.3, aimError: 0, circle: 1 });
    brain.think -= ctx.dt;
    if (brain.think <= 0) {
      brain.think = 0.12 + (1 - level) * 0.85 + 0.1 + ctx.rand() * 0.3;
      brain.aimError = (ctx.rand() * 2 - 1) * (0.03 + (1 - level) * 0.42);
      brain.circle = ctx.rand() < 0.5 ? -1 : 1;
    }
    let mark = null;
    let best = Infinity;
    for (const t of state.tanks) {
      if (t === me || t.wrecked > 0) continue;
      const d = (t.x - me.x) ** 2 + (t.z - me.z) ** 2;
      if (d < best) {
        best = d;
        mark = t;
      }
    }
    if (!mark) return {};
    const dx = mark.x - me.x;
    const dz = mark.z - me.z;
    const d = Math.max(0.01, Math.hypot(dx, dz));
    const want = Math.atan2(dx, dz) + brain.aimError;
    const yaw = me.turret + wrap(want - me.turret) * Math.min(1, (2 + level * 6) * ctx.dt);
    const m = muzzle(yaw);
    // A wooden crate in the way is worth a shell; a stone block is not.
    const block = firstBlock(state, me, mark);
    const fire = (!block || block.breakable) && (m.x * dx + m.z * dz) / d > 0.985 && me.reload === 0;
    // Keep the range open and circle rather than ramming.
    const toward = d > 15 ? 1 : d < 7 ? -0.8 : 0;
    const tx = dx / d;
    const tz = dz / d;
    const pace = 0.62 + 0.38 * level;
    let mx = tx * toward - tz * brain.circle * 0.7;
    let mz = tz * toward + tx * brain.circle * 0.7;
    const l = Math.hypot(mx, mz);
    if (l > 1) {
      mx /= l;
      mz /= l;
    }
    return { move: { x: mx * pace, z: mz * pace }, aim: { x: me.x + m.x * 6, z: me.z + m.z * 6 }, action: fire };
  },

  view(state, v) {
    v.ground('sand');
    v.camera.frame(state.half + 1, state.half + 1, 60);
    const h = state.half;
    v.box('wall-n', 0, -h - 0.4, h * 2 + 1.6, 0.8, { h: 1.2, color: 'stone' });
    v.box('wall-s', 0, h + 0.4, h * 2 + 1.6, 0.8, { h: 1.2, color: 'stone' });
    v.box('wall-w', -h - 0.4, 0, 0.8, h * 2, { h: 1.2, color: 'stone' });
    v.box('wall-e', h + 0.4, 0, 0.8, h * 2, { h: 1.2, color: 'stone' });
    state.crates.forEach((c, i) => {
      if (c.solid) v.box(`crate${i}`, c.x, c.z, c.half * 2, c.half * 2, { h: c.breakable ? c.half * 1.4 : 2.2, color: c.breakable ? 'wood' : 'stone' });
    });
    for (const t of state.tanks) {
      const wrecked = t.wrecked > 0;
      v.box(`hull${t.seat}`, t.x, t.z, t.r * 1.7, t.r * 2, { h: 0.6, yaw: t.yaw, color: wrecked ? 'dark' : 'seat', seat: t.seat });
      if (!wrecked) {
        const m = muzzle(t.turret);
        v.box(`gun${t.seat}`, t.x + m.x * t.r * 0.8, t.z + m.z * t.r * 0.8, 0.22, t.r * 1.3, { h: 0.22, y: 0.75, yaw: t.turret, color: 'dark' });
      }
      v.player(t.seat, { x: t.x, z: t.z, r: t.r * 0.5 }, { pose: wrecked ? 'sad' : 'ride', y: 0.6, yaw: t.turret, hidden: wrecked });
    }
    for (const s of state.shells) v.ball(`shell${s.id}`, s.x, s.z, SHELL_RADIUS, { y: 0.7, color: 'dark' });
    v.hud({
      objective: 'Aim, fire, and bank shells off the walls.',
      alert: null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.tanks.map((t) => ({ seat: t.seat, score: t.kills, up: t.wrecked <= 0, label: t.wrecked > 0 ? `back in ${Math.ceil(t.wrecked)}` : null })),
    });
  },

  effect(e, v) {
    if (e.kind === 'wreck') {
      v.sound('hit');
      v.burst(e.x, e.z, 'orange');
    } else if (e.kind === 'splinter') {
      v.sound('crack');
      v.burst(e.x, e.z, 'wood');
    } else if (e.kind === 'shell') v.sound('pop');
    else if (e.kind === 'ricochet') v.sound('tick');
    else if (e.kind === 'rollout') v.sound('power');
  },
});
