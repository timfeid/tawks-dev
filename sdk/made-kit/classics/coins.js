import { defineGame, ring, body, collide, keepInside, dist, norm, rankBy } from '@tawks/made-kit';

const RADIUS = 14;
const SECONDS = 60;
const BRONZE = 1;
const GOLD = 5;
const DROP_HEIGHT = 9;
const BRONZE_FALL = 7;
// Gold drifts down, so the whole field has time to converge on it.
const GOLD_FALL = 3.2;
const RAIN_PER_PLAYER = 3;
const FLOOR_MAX = 40;
const GOLD_FROM = 26;
const GOLD_EVERY = 6;
const LAST_GOLD_BY = SECONDS - 4;
const PICKUP_RANGE = 1.2;
// A coin at shoulder height is close enough to snatch out of the air.
const CATCH_HEIGHT = 1.4;
const RUN = 8.5;
const CHARGE_S = 0.38;
const CHARGE_COOLDOWN = 3;
const CHARGE_SPEED = 2.6;
const CHARGE_RANGE = 1.35 + 0.55;
const PUNCH_S = 0.18;
const PUNCH_COOLDOWN = 1.25;
const PUNCH_RANGE = 1.45 + 0.55;
const KNOCKBACK = 11;
const PUNCH_SHARE = 0.18;
const PUNCH_MAX = 3;
const PUNCH_FORCE = 6;
const PUNCH_SAFE_S = 1;
const SAFE_S = 2;
const SPILL_SHARE = 0.3;
const SPILL_MAX = 6;
const SCATTER_S = 0.45;
const CHASE_RANGE = 6.5;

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
  if (Math.hypot(p.vx, p.vz) > 0.2) p.yaw = Math.atan2(p.vx, p.vz);
}

// Coins keep two decimals so a full floor of them stays a small state.
const cents = (n) => Math.round(n * 100) / 100;
const toward = (from, to) => norm({ x: to.x - from.x, z: to.z - from.z });
const goldDue = (state) => {
  const at = SECONDS - GOLD_FROM + state.golds * GOLD_EVERY;
  return at <= LAST_GOLD_BY ? at : null;
};

function drop(state, ctx, value) {
  const a = ctx.rand() * Math.PI * 2;
  const out = state.radius * 0.86 * Math.sqrt(ctx.rand());
  const coin = { id: state.next++, x: cents(Math.cos(a) * out), z: cents(Math.sin(a) * out), y: DROP_HEIGHT, value, scatter: 0 };
  state.coins.push(coin);
  if (value > BRONZE) ctx.emit({ kind: 'gold', x: coin.x, z: coin.z });
}

/** Knocked-loose coins land around whoever dropped them. */
function scatter(state, ctx, at, count) {
  for (let i = 0; i < count; i++) {
    const a = ctx.rand() * Math.PI * 2;
    const out = 1.3 + ctx.rand() * 1.4;
    let x = at.x + Math.cos(a) * out;
    let z = at.z + Math.sin(a) * out;
    const away = Math.hypot(x, z);
    const edge = state.radius - 1;
    if (away > edge) {
      x = (x / away) * edge;
      z = (z / away) * edge;
    }
    state.coins.push({ id: state.next++, x: cents(x), z: cents(z), y: 1.3, value: BRONZE, scatter: SCATTER_S });
  }
}

function knock(state, ctx, mark, { share, most, push, force, safe }) {
  const loose = Math.min(Math.ceil(mark.purse * share), most, mark.purse);
  mark.purse -= loose;
  mark.safe = safe;
  mark.vx += (push.x * force) / mark.mass;
  mark.vz += (push.z * force) / mark.mass;
  scatter(state, ctx, mark, loose);
  ctx.emit({ kind: 'spill', x: mark.x, z: mark.z, coins: loose });
}

export default defineGame({
  meta: {
    name: 'Coin Scramble',
    players: [2, 8],
    controls: 'move_action',
    seconds: SECONDS,
    goal: 'Grab the coins raining onto the floor',
    win: 'The fullest purse when the clock runs out wins',
    rules: 'Coins rain in all round; walk over them to pick them up. Press action to charge and knock a rival\'s coins loose, or the second button (Shift or E) for a quick punch that spills a few. In the last stretch gold coins worth five drift down.',
  },

  setup(ctx) {
    const size = Math.sqrt(Math.max(4, ctx.seats.length) / 4);
    const radius = RADIUS * size;
    const spots = ring(ctx.seats.length, radius * 0.5, 0.4);
    return {
      radius,
      floorMax: Math.ceil((FLOOR_MAX * Math.max(4, ctx.seats.length)) / 4),
      goldFall: GOLD_FALL / size,
      rain: 0,
      golds: 0,
      next: 0,
      coins: [],
      players: ctx.seats.map((s, i) => ({
        seat: s.seat,
        ...body(spots[i].x, spots[i].z, { r: 0.55 * s.body.radius, mass: s.body.mass }),
        speed: s.body.speed,
        purse: 0,
        charge: 0,
        cooldown: 0,
        punch: 0,
        punchCooldown: 0,
        safe: 0,
      })),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    const due = goldDue(state);
    if (due !== null && ctx.time >= due) {
      state.golds += 1;
      drop(state, ctx, GOLD);
    }
    state.rain -= dt;
    if (state.rain <= 0 && state.coins.length < state.floorMax) {
      state.rain = (RAIN_PER_PLAYER / state.players.length) * (0.75 + ctx.rand() * 0.5);
      drop(state, ctx, BRONZE);
    }

    const arena = { r: state.radius };
    for (const p of state.players) {
      const input = ctx.input(p.seat);
      p.cooldown = Math.max(0, p.cooldown - dt);
      p.punchCooldown = Math.max(0, p.punchCooldown - dt);
      p.safe = Math.max(0, p.safe - dt);
      p.charge = Math.max(0, p.charge - dt);
      p.punch = Math.max(0, p.punch - dt);
      if (input.pressed('alt') && p.punchCooldown === 0 && p.charge === 0) {
        p.punch = PUNCH_S;
        p.punchCooldown = PUNCH_COOLDOWN;
        ctx.emit({ kind: 'punch' });
      }
      if (input.pressed('action') && p.cooldown === 0 && p.charge === 0) {
        p.charge = CHARGE_S;
        p.cooldown = CHARGE_COOLDOWN;
        const aim = norm(Math.abs(input.move.x) + Math.abs(input.move.z) > 0.1 ? input.move : { x: p.vx, z: p.vz });
        const fallback = aim.x === 0 && aim.z === 0 ? { x: Math.sin(p.yaw), z: Math.cos(p.yaw) } : aim;
        p.vx = fallback.x * RUN * CHARGE_SPEED * p.speed;
        p.vz = fallback.z * RUN * CHARGE_SPEED * p.speed;
        ctx.emit({ kind: 'dive' });
      }
      if (p.charge > 0) run(p, { x: 0, z: 0 }, dt, RUN * CHARGE_SPEED * p.speed);
      else run(p, input.move, dt, RUN * p.speed);
      keepInside(p, arena, { bounce: 0 });
    }
    collide(state.players, { bounce: 0 });
    for (const p of state.players) keepInside(p, arena, { bounce: 0 });

    for (const c of state.coins) {
      c.scatter = cents(Math.max(0, c.scatter - dt));
      c.y = cents(Math.max(0, c.y - (c.value > BRONZE ? state.goldFall : BRONZE_FALL) * dt));
    }

    for (const hitter of state.players) {
      if (hitter.charge === 0) continue;
      let mark = null;
      let best = Infinity;
      for (const p of state.players) {
        if (p === hitter || p.safe > 0) continue;
        const d = dist(hitter, p);
        if (d <= CHARGE_RANGE && d < best) {
          best = d;
          mark = p;
        }
      }
      if (!mark) continue;
      const push = norm({ x: hitter.vx, z: hitter.vz });
      knock(state, ctx, mark, { share: SPILL_SHARE, most: SPILL_MAX, push, force: KNOCKBACK, safe: SAFE_S });
      hitter.charge = 0;
    }
    for (const hitter of state.players) {
      if (hitter.punch === 0) continue;
      const f = { x: Math.sin(hitter.yaw), z: Math.cos(hitter.yaw) };
      let mark = null;
      let best = Infinity;
      for (const p of state.players) {
        if (p === hitter || p.safe > 0) continue;
        const dx = p.x - hitter.x;
        const dz = p.z - hitter.z;
        const d = Math.hypot(dx, dz);
        if (d <= PUNCH_RANGE && dx * f.x + dz * f.z > d * 0.45 && d < best) {
          best = d;
          mark = p;
        }
      }
      if (!mark) continue;
      knock(state, ctx, mark, { share: PUNCH_SHARE, most: PUNCH_MAX, push: f, force: PUNCH_FORCE, safe: PUNCH_SAFE_S });
      hitter.punch = 0;
    }

    for (let i = state.coins.length - 1; i >= 0; i--) {
      const c = state.coins[i];
      if (c.y > CATCH_HEIGHT || c.scatter > 0) continue;
      let taker = null;
      let best = PICKUP_RANGE;
      for (const p of state.players) {
        const d = dist(p, c);
        if (d <= best) {
          best = d;
          taker = p;
        }
      }
      if (!taker) continue;
      state.coins.splice(i, 1);
      taker.purse += c.value;
      ctx.emit({ kind: 'grab', x: c.x, z: c.z, gold: c.value > BRONZE });
    }

    if (ctx.time >= SECONDS) ctx.end(rankBy(state.players, 'purse'));
  },

  bot(state, seat, ctx) {
    const me = state.players.find((p) => p.seat === seat);
    const skill = ctx.skill(seat);
    const pace = 0.62 + 0.38 * skill;
    // Somebody richer within reach is worth more than the next coin.
    let mark = null;
    let best = Infinity;
    for (const p of state.players) {
      if (p.seat === seat || p.safe > 0 || p.purse < me.purse + 4) continue;
      const d = dist(me, p);
      if (d <= CHASE_RANGE && d < best) {
        best = d;
        mark = p;
      }
    }
    if (mark && me.cooldown === 0) {
      const s = toward(me, mark);
      return { move: { x: s.x * pace, z: s.z * pace }, action: best <= CHARGE_RANGE - 0.55 + 0.8 && ctx.rand() < 0.01 + skill * 0.06 };
    }
    let target = null;
    let worth = -Infinity;
    for (const c of state.coins) {
      if (c.scatter > 0) continue;
      const w = c.value / (dist(me, c) + 2);
      if (w > worth) {
        worth = w;
        target = c;
      }
    }
    const s = toward(me, target || { x: 0, z: 0 });
    // A rival in the way of the next coin gets a punch; a coin far off is worth a dive.
    const f = { x: Math.sin(me.yaw), z: Math.cos(me.yaw) };
    const inFront = state.players.some((p) => {
      if (p === me || p.safe > 0 || p.purse === 0) return false;
      const dx = p.x - me.x;
      const dz = p.z - me.z;
      const d = Math.hypot(dx, dz);
      return d <= PUNCH_RANGE - 0.3 && dx * f.x + dz * f.z > d * 0.6;
    });
    const punch = inFront && me.punchCooldown === 0 && ctx.rand() < 0.02 + skill * 0.06;
    const dive = !!target && me.cooldown === 0 && dist(me, target) > 7 && ctx.rand() < 0.005 + skill * 0.02;
    return { move: { x: s.x * pace, z: s.z * pace }, alt: punch, action: dive };
  },

  view(state, v) {
    v.ground('stone');
    v.camera.frame(state.radius + 2, state.radius + 2, 54);
    v.disc('floor', 0, 0, state.radius, { color: 'sand', height: 0.12, y: -0.12 });
    v.disc('rim', 0, 0, state.radius + 0.4, { color: 'wood', height: 0.1, y: -0.14 });
    for (const c of state.coins) {
      const gold = c.value > BRONZE;
      v.ball(`c${c.id}`, c.x, c.z, gold ? 0.42 : 0.26, { y: c.y + (gold ? 0.42 : 0.26), color: gold ? 'gold' : 'orange', spin: v.time * 2.2 + c.id });
      if (c.y > 0.4) v.marker(`m${c.id}`, c.x, c.z, gold ? 0.7 : 0.4, { color: gold ? 'gold' : 'orange', y: 0.02 });
    }
    for (const p of state.players) {
      const pose = p.charge > 0 ? 'ride' : p.punch > 0 ? 'play' : p.safe > 0 ? 'wave' : Math.hypot(p.vx, p.vz) > 0.8 ? 'ride' : 'idle';
      v.player(p.seat, p, { pose });
    }
    const due = goldDue(state);
    const falling = state.coins.some((c) => c.value > BRONZE && c.y > 0.5);
    v.hud({
      objective: 'Grab the coins. Most coins wins.',
      alert: falling ? 'Gold coin falling' : due !== null && due - v.time <= 4 ? 'Gold coin coming' : null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({ seat: p.seat, score: p.purse })),
    });
  },

  effect(e, v) {
    if (e.kind === 'grab') v.sound(e.gold ? 'win' : 'coin');
    else if (e.kind === 'spill') {
      v.sound('hit');
      if (e.coins > 0) v.burst(e.x, e.z, 'gold');
    } else if (e.kind === 'gold') {
      v.sound('bell');
      v.burst(e.x, e.z, 'gold');
    } else v.sound('bump');
  },
});
