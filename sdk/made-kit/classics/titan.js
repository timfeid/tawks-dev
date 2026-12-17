import { defineGame, ring, body, collide, keepInside, dist, norm, rankBy } from '@tawks/made-kit';

const RADIUS = 18;
const TITAN_RADIUS = 3.2;
const TITAN_HEALTH = 60;
const CORE_RANGE = 4.6;
const STRIKE_COOLDOWN = 0.55;
const DOWN_S = 2.5;
const SECONDS = 100;
const WINDED_S = 3;
// The open core throbs on a beat; only a strike on the throb lands.
const CORE_PERIOD = 0.8;
const CORE_WINDOW = 0.15;
const CRITICAL_DAMAGE = 2;
// An off-beat swing glances off and leaves the raider off balance.
const GLANCE_COOLDOWN = 0.9;
const SLAM_RADIUS = 9.5;
const SWEEP_RANGE = 8;
const CHARGE_SPEED = 11;
const RUN = 8.5;
const ATTACKS = {
  slam: { windUp: 1.3, strike: 0.5 },
  sweep: { windUp: 1, strike: 0.45 },
  charge: { windUp: 1.5, strike: 1.4 },
};

// Party footing: a quick start, and friction that stops you within a few tenths of a second.
function run(p, move, dt, speed) {
  const push = Math.min(1, Math.hypot(move.x, move.z));
  if (push > 1e-3) {
    const l = Math.hypot(move.x, move.z);
    const wx = move.x / l;
    const wz = move.z / l;
    const add = Math.max(0, speed * push - (p.vx * wx + p.vz * wz));
    const step = Math.min(55 * dt, add);
    p.vx += wx * step;
    p.vz += wz * step;
  }
  const moving = Math.hypot(p.vx, p.vz);
  if (moving > 0) {
    const drop = moving * 9 * dt * Math.min(1.2, Math.max(0.7, 2 - p.mass)) * (push > 0.1 ? 0.35 : 1);
    const keep = Math.max(0, moving - drop) / moving;
    p.vx *= keep;
    p.vz *= keep;
  }
  p.x += p.vx * dt;
  p.z += p.vz * dt;
  if (moving > 0.3) p.yaw = Math.atan2(p.vx, p.vz);
}

const toward = (from, to) => norm({ x: to.x - from.x, z: to.z - from.z });
const wrap = (a) => {
  let x = a % (Math.PI * 2);
  if (x > Math.PI) x -= Math.PI * 2;
  if (x < -Math.PI) x += Math.PI * 2;
  return x;
};
/** Where the open core is in its throb, 0 to 1 with the peak at a half. */
const corePhase = (titan, earlier = 0) => ((((WINDED_S - titan.timer - earlier) / CORE_PERIOD) % 1) + 1) % 1;
// On the throb now, or within the last 150 ms, so a swing sent a moment late still counts.
const onBeat = (titan) => [0, 0.05, 0.1, 0.15].some((lag) => Math.abs(corePhase(titan, lag) - 0.5) <= CORE_WINDOW);

function nearestRaider(state) {
  const t = state.titan;
  const n = state.players.length;
  let best = null;
  let bestD = Infinity;
  let bestRank = Infinity;
  state.players.forEach((p, i) => {
    if (p.down > 0) return;
    const d = (p.x - t.x) ** 2 + (p.z - t.z) ** 2;
    // The starting ring is equidistant; give each seat a fair chance to be the first target.
    const rank = (i + n - state.firstTarget) % n;
    if (d < bestD - 0.01 || (Math.abs(d - bestD) < 0.01 && rank < bestRank)) {
      best = p;
      bestD = d;
      bestRank = rank;
    }
  });
  return best;
}

export default defineGame({
  meta: {
    name: 'Titan Siege',
    players: [2, 8],
    controls: 'move_action',
    seconds: SECONDS,
    goal: 'Dodge the titan, then strike its core while it is winded',
    win: 'Whoever lands the most hits on the core wins',
    rules: 'A huge toadstool titan winds up a slam, a sweep or a charge; get clear before it lands or you are knocked down. After each attack it is winded and its core opens. Press action next to it on the core\'s throb to land a hit; a swing off the beat glances off. If the titan falls, the round ends early.',
  },

  setup(ctx) {
    const size = Math.sqrt(Math.max(4, ctx.seats.length) / 4);
    const radius = RADIUS * size;
    const spots = ring(ctx.seats.length, radius * 0.7, ctx.rand() * Math.PI * 2);
    const health = Math.ceil((TITAN_HEALTH * Math.max(4, ctx.seats.length)) / 4);
    return {
      radius,
      size,
      firstTarget: Math.floor(ctx.rand() * ctx.seats.length),
      lastSwing: {},
      late: {},
      titan: { x: 0, z: 0, yaw: 0, health, maxHealth: health, state: 'stalk', attack: 'slam', timer: 2 },
      players: ctx.seats.map((s, i) => ({
        seat: s.seat,
        ...body(spots[i].x, spots[i].z, { r: 0.55 * s.body.radius, mass: s.body.mass }),
        speed: s.body.speed,
        hits: 0,
        downs: 0,
        down: 0,
        cooldown: 0,
        swing: 0,
        swings: 0,
      })),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    const t = state.titan;
    const open = t.state === 'winded';
    const beat = open && onBeat(t);
    const arena = { r: state.radius };
    for (const p of state.players) {
      p.cooldown = Math.max(0, p.cooldown - dt);
      p.swing = Math.max(0, p.swing - dt);
      if (p.down > 0) {
        p.down -= dt;
        run(p, { x: 0, z: 0 }, dt, RUN);
        keepInside(p, arena, { bounce: 0 });
        continue;
      }
      const input = ctx.input(p.seat);
      run(p, input.move, dt, RUN * p.speed);
      keepInside(p, arena, { bounce: 0 });
      if (!input.pressed('action') || p.cooldown > 0) continue;
      p.swing = 0.25;
      p.swings += 1;
      const close = dist(p, t) <= TITAN_RADIUS + CORE_RANGE;
      if (close && open && !beat) {
        p.cooldown = GLANCE_COOLDOWN;
        ctx.emit({ kind: 'glance', x: p.x, z: p.z });
      } else if (close && open) {
        p.cooldown = STRIKE_COOLDOWN;
        p.hits += 1;
        t.health = Math.max(0, t.health - CRITICAL_DAMAGE);
        ctx.emit({ kind: 'strike', x: p.x, z: p.z, down: t.health === 0 });
      } else p.cooldown = STRIKE_COOLDOWN;
    }
    collide(state.players, { bounce: 0 });
    for (const p of state.players) {
      keepInside(p, arena, { bounce: 0 });
      // Nobody walks through the titan.
      const d = dist(p, t);
      const reach = TITAN_RADIUS + 0.55;
      if (d < reach && d > 0.01) {
        p.x = t.x + ((p.x - t.x) / d) * reach;
        p.z = t.z + ((p.z - t.z) / d) * reach;
      }
    }

    t.timer -= dt;
    const mark = nearestRaider(state);
    if (mark) {
      const want = Math.atan2(mark.x - t.x, mark.z - t.z);
      t.yaw += wrap(want - t.yaw) * Math.min(1, (t.state === 'stalk' ? 1.6 : 0.4) * dt);
    }
    const knockDown = (p) => {
      if (p.down > 0) return;
      p.down = DOWN_S / p.mass;
      p.downs += 1;
      const away = toward(t, p);
      p.vx = (away.x * 12) / p.mass;
      p.vz = (away.z * 12) / p.mass;
      ctx.emit({ kind: 'floored', x: p.x, z: p.z });
    };
    const land = () => {
      const f = { x: Math.sin(t.yaw), z: Math.cos(t.yaw) };
      for (const p of state.players) {
        if (p.down > 0) continue;
        const d = dist(p, t);
        if (t.attack === 'slam' && d <= SLAM_RADIUS) knockDown(p);
        else if (t.attack === 'sweep' && d <= SWEEP_RANGE && ((p.x - t.x) * f.x + (p.z - t.z) * f.z) / Math.max(0.01, d) > 0.15) knockDown(p);
        else if (t.attack === 'charge' && d <= TITAN_RADIUS + 1.6) knockDown(p);
      }
    };
    if (t.state === 'stalk') {
      // Lumber after the nearest raider until it is ready to swing.
      if (mark) {
        const step = toward(t, mark);
        t.x += step.x * 3.1 * dt;
        t.z += step.z * 3.1 * dt;
      }
      if (t.timer <= 0) {
        const close = mark ? dist(mark, t) : 99;
        t.attack =
          close < SWEEP_RANGE * 0.8 ? (ctx.rand() < 0.5 ? 'sweep' : 'slam') : close > 12 * state.size ? 'charge' : ctx.rand() < 0.5 ? 'slam' : 'charge';
        t.state = 'winding';
        t.timer = ATTACKS[t.attack].windUp;
        ctx.emit({ kind: 'windup' });
      }
    } else if (t.state === 'winding') {
      if (t.timer <= 0) {
        t.state = 'striking';
        t.timer = ATTACKS[t.attack].strike;
        ctx.emit({ kind: 'slam', x: t.x, z: t.z, attack: t.attack });
        if (t.attack !== 'charge') land();
      }
    } else if (t.state === 'striking') {
      if (t.attack === 'charge') {
        t.x += Math.sin(t.yaw) * CHARGE_SPEED * dt;
        t.z += Math.cos(t.yaw) * CHARGE_SPEED * dt;
        land();
      }
      if (t.timer <= 0) {
        t.state = 'winded';
        t.timer = WINDED_S;
        ctx.emit({ kind: 'winded' });
      }
    } else if (t.timer <= 0) {
      t.state = 'stalk';
      t.timer = 1.6 + ctx.rand() * 1.4;
    }
    const out = Math.hypot(t.x, t.z);
    const edge = state.radius - TITAN_RADIUS;
    if (out > edge) {
      t.x = (t.x / out) * edge;
      t.z = (t.z / out) * edge;
    }

    if (t.health <= 0 || ctx.time >= SECONDS) ctx.end(rankBy(state.players, (p) => p.hits * 1000 - p.downs));
  },

  bot(state, seat, ctx) {
    const me = state.players.find((p) => p.seat === seat);
    if (me.down > 0) return {};
    const t = state.titan;
    const level = ctx.skill(seat);
    const away = dist(me, t);
    const to = toward(me, t);
    const back = { x: -to.x, z: -to.z };
    const circle = { x: -to.z, z: to.x };
    let move;
    if (t.state === 'winding' || t.state === 'striking') {
      // A slow reader is still ambling in when the swing lands.
      const reading = t.timer < ATTACKS[t.attack].windUp - (0.12 + (1 - level) * 0.85);
      move = away < SLAM_RADIUS + 1.5 && reading ? back : circle;
    } else if (t.state === 'winded') move = away > TITAN_RADIUS + CORE_RANGE * 0.7 ? to : { x: 0, z: 0 };
    else move = away < 9 ? back : circle;
    const onThrob = Math.abs(corePhase(t) - 0.5) <= CORE_WINDOW * 0.6;
    // One decision per throb gives a missed beat a real cost.
    const canTry =
      t.state === 'winded' && away <= TITAN_RADIUS + CORE_RANGE && me.cooldown === 0 && onThrob && ctx.time - (state.lastSwing[seat] ?? -10) >= CORE_PERIOD * 0.75;
    if (canTry) {
      state.lastSwing[seat] = ctx.time;
      // A clumsy bot mistimes the beat: it still swings, a moment late, and glances off.
      if (ctx.rand() < Math.min(0.7, (1 - level) * 1.5)) state.late[seat] = ctx.time + 0.45;
      else return { move, action: true };
    }
    const late = state.late[seat] !== undefined && ctx.time >= state.late[seat];
    if (late) delete state.late[seat];
    return { move, action: late };
  },

  view(state, v) {
    v.ground('grass');
    v.camera.frame(state.radius + 1, state.radius + 1, 55);
    v.disc('yard', 0, 0, state.radius, { color: 'sand', height: 0.1, y: -0.1 });
    const t = state.titan;
    const f = { x: Math.sin(t.yaw), z: Math.cos(t.yaw) };
    if (t.state === 'winding') {
      if (t.attack === 'slam') v.marker('warn', t.x, t.z, SLAM_RADIUS, { color: 'danger', y: 0.03 });
      else if (t.attack === 'sweep') {
        for (let i = -2; i <= 2; i++) {
          const a = t.yaw + i * 0.55;
          v.marker(`warn${i}`, t.x + Math.sin(a) * SWEEP_RANGE * 0.6, t.z + Math.cos(a) * SWEEP_RANGE * 0.6, SWEEP_RANGE * 0.32, { color: 'danger', y: 0.03 });
        }
      } else {
        const len = CHARGE_SPEED * ATTACKS.charge.strike;
        v.box('warn', t.x + f.x * len * 0.5, t.z + f.z * len * 0.5, (TITAN_RADIUS + 1.6) * 2, len, { h: 0.04, yaw: t.yaw, color: 'danger' });
      }
    }
    const winding = t.state === 'winding';
    const shake = winding ? Math.sin(v.time * 30) * 0.15 : 0;
    v.disc('stem', t.x, t.z, TITAN_RADIUS * 0.55, { height: 3, color: 'snow' });
    v.ball('cap', t.x + shake, t.z, TITAN_RADIUS, { y: 2 + (winding ? 0.6 : 0), color: winding ? 'orange' : 'red' });
    for (let i = 0; i < 5; i++) {
      const a = (i / 5) * Math.PI * 2 + 0.4;
      v.ball(`spot${i}`, t.x + shake + Math.sin(a) * TITAN_RADIUS * 0.6, t.z + Math.cos(a) * TITAN_RADIUS * 0.6, 0.6, { y: 2 + TITAN_RADIUS * 1.8 - 0.6 + (winding ? 0.6 : 0), color: 'snow' });
    }
    if (t.state === 'winded') {
      const throb = 1 - Math.abs(corePhase(t) - 0.5) * 2;
      v.ball('core', t.x + f.x * (TITAN_RADIUS * 0.6), t.z + f.z * (TITAN_RADIUS * 0.6), 0.6 + throb * 0.5, { y: 1.2, color: onBeat(t) ? 'gold' : 'yellow' });
      v.marker('reach', t.x, t.z, TITAN_RADIUS + CORE_RANGE, { color: 'gold', y: 0.03 });
    }
    for (const p of state.players) {
      const pose = p.down > 0 ? 'sit' : p.swing > 0 ? 'play' : Math.hypot(p.vx, p.vz) > 0.8 ? 'ride' : 'idle';
      v.player(p.seat, p, { pose });
    }
    const alert =
      t.state === 'winding'
        ? t.attack === 'slam'
          ? 'Slam coming: get clear'
          : t.attack === 'sweep'
            ? 'Sweep coming: get behind it'
            : 'Charge coming: get out of its way'
        : t.state === 'winded'
          ? 'Core open: strike on the throb'
          : null;
    v.hud({
      objective: 'Dodge, then hit the core on its throb.',
      alert,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({ seat: p.seat, score: p.hits })),
      meter: { label: 'Titan', value: t.health / t.maxHealth, color: 'red' },
    });
  },

  effect(e, v) {
    if (e.kind === 'strike') {
      v.sound(e.down ? 'win' : 'hit');
      v.burst(e.x, e.z, 'gold');
    } else if (e.kind === 'glance') v.sound('blocked');
    else if (e.kind === 'floored') {
      v.sound('thud');
      v.burst(e.x, e.z, 'sand');
    } else if (e.kind === 'slam') {
      v.sound('crack');
      v.burst(e.x, e.z, 'stone');
    } else if (e.kind === 'windup') v.sound('tick');
    else if (e.kind === 'winded') v.sound('bell');
  },
});
