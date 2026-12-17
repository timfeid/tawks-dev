import { defineGame, ring, body, collide, keepInside, dist, norm, rankOuts } from '@tawks/made-kit';

const RADIUS = 13;
const RUN = 8.5;
const PASS_RANGE = 1.5 + 0.55;
const PASS_LOCK = 0.85;
const CARRIER_SPEED = 1.16;
const FUSE_MIN = 7;
const FUSE_MAX = 13;
const RELIGHT_S = 2;
const SECONDS = 95;
// One bomb would settle a two-player round in ten seconds, so a pair gets two lives each.
const livesFor = (n) => (n === 2 ? 2 : 1);
// A skilled carrier prefers a slower target even across much of the arena.
const TARGET_SKILL_WEIGHT = 100;

const radiusFor = (n) => RADIUS * Math.sqrt(Math.max(4, n) / 4);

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
  if (moving > 0.2) p.yaw = Math.atan2(p.vx, p.vz);
}

const toward = (from, to) => norm({ x: to.x - from.x, z: to.z - from.z });

export default defineGame({
  meta: {
    name: 'Hot Potato Panic',
    players: [2, 8],
    controls: 'move',
    seconds: SECONDS,
    goal: 'Touch a rival to hand them the lit bomb',
    win: 'The last one who has not been blown up wins',
    lose: 'Hold the bomb when the fuse runs out and you are out',
    rules: 'Someone holds a lit bomb. Run into a rival to pass it on; you cannot pass it straight back. Whoever holds it when the fuse ends is out, and a new bomb is lit. Carrying it makes you a little quicker. With only two of you, each has two lives.',
  },

  setup(ctx) {
    const radius = radiusFor(ctx.seats.length);
    const spots = ring(ctx.seats.length, radius * 0.6, 0.2);
    const players = ctx.seats.map((s, i) => ({
      seat: s.seat,
      bot: s.bot,
      ...body(spots[i].x, spots[i].z, { r: 0.55 * s.body.radius, mass: s.body.mass }),
      speed: s.body.speed,
      lives: livesFor(ctx.seats.length),
      out: null,
    }));
    return {
      radius,
      players,
      holder: players[Math.floor(ctx.rand() * players.length)].seat,
      fuse: FUSE_MIN + ctx.rand() * (FUSE_MAX - FUSE_MIN),
      lock: PASS_LOCK,
      relight: 0,
    };
  },

  tick(state, ctx) {
    const arena = { r: state.radius };
    state.lock = Math.max(0, state.lock - ctx.dt);
    const alive = state.players.filter((p) => p.out === null);
    for (const p of alive) {
      const fast = state.holder === p.seat ? CARRIER_SPEED : 1;
      run(p, ctx.input(p.seat).move, ctx.dt, RUN * fast * p.speed);
      keepInside(p, arena, { bounce: 0 });
    }
    collide(alive, { bounce: 0 });
    for (const p of alive) keepInside(p, arena, { bounce: 0 });

    if (state.holder !== null) {
      const carrier = state.players.find((p) => p.seat === state.holder);
      if (state.lock === 0) {
        let mark = null;
        let best = Infinity;
        for (const p of alive) {
          if (p === carrier) continue;
          const d = dist(carrier, p);
          if (d <= PASS_RANGE && d < best) {
            best = d;
            mark = p;
          }
        }
        if (mark) {
          state.holder = mark.seat;
          // Skilled bots answer a handoff sooner; people keep the full grace.
          state.lock = mark.bot ? PASS_LOCK * (1 - 0.9 * ctx.skill(mark.seat)) : PASS_LOCK;
          ctx.emit({ kind: 'pass', x: mark.x, z: mark.z });
        }
      }
      state.fuse -= ctx.dt;
      if (state.fuse <= 0) {
        const p = state.players.find((q) => q.seat === state.holder);
        p.lives -= 1;
        if (p.lives === 0) {
          p.out = ctx.time;
          p.vx = 0;
          p.vz = 0;
        }
        state.holder = null;
        state.relight = RELIGHT_S;
        ctx.emit({ kind: 'boom', x: p.x, z: p.z, out: p.lives === 0 });
      }
    } else if (state.relight > 0) {
      state.relight -= ctx.dt;
      const left = state.players.filter((p) => p.out === null);
      if (state.relight <= 0 && left.length >= 2) {
        state.holder = left[Math.floor(ctx.rand() * left.length)].seat;
        state.fuse = FUSE_MIN + ctx.rand() * (FUSE_MAX - FUSE_MIN);
        state.lock = PASS_LOCK;
        ctx.emit({ kind: 'light' });
      }
    }

    const standing = state.players.filter((p) => p.out === null).length;
    if (standing <= 1 || ctx.time >= SECONDS) ctx.end(rankOuts(state.players));
  },

  bot(state, seat, ctx) {
    const me = state.players.find((p) => p.seat === seat);
    if (me.out !== null) return {};
    const skill = ctx.skill(seat);
    let stick = { x: 0, z: 0 };
    if (state.holder === seat) {
      let mark = null;
      let best = Infinity;
      for (const p of state.players) {
        if (p.seat === seat || p.out !== null) continue;
        const cost = dist(me, p) + skill * ctx.skill(p.seat) * TARGET_SKILL_WEIGHT;
        if (cost < best) {
          best = cost;
          mark = p;
        }
      }
      if (mark) stick = toward(me, mark);
    } else if (state.holder !== null) {
      // Get away from the bomb, but stay inside rather than hugging the wall.
      const holder = state.players.find((p) => p.seat === state.holder);
      const away = toward(holder, me);
      const pullIn = toward(me, { x: 0, z: 0 });
      const w = Math.min(1, Math.hypot(me.x, me.z) / state.radius) ** 2;
      stick = { x: away.x * (1 - w) + pullIn.x * w, z: away.z * (1 - w) + pullIn.z * w };
    }
    const pace = 0.62 + 0.38 * skill;
    return { move: { x: stick.x * pace, z: stick.z * pace } };
  },

  view(state, v) {
    v.ground('sand');
    v.camera.frame(state.radius + 2, state.radius + 2, 54);
    v.disc('arena', 0, 0, state.radius, { color: 'grass', height: 0.12, y: -0.12 });
    v.disc('rim', 0, 0, state.radius + 0.4, { color: 'wood', height: 0.1, y: -0.14 });
    const holder = state.players.find((p) => p.seat === state.holder);
    for (const p of state.players) {
      const pose = p.out !== null ? 'sad' : p === holder ? 'ride' : Math.hypot(p.vx, p.vz) > 0.8 ? 'ride' : 'idle';
      v.player(p.seat, p, { pose, hidden: p.out !== null && v.time - p.out > 1.5 });
    }
    if (holder) {
      // The spark flickers faster as the fuse burns down.
      const urgency = Math.max(0.6, 8 - state.fuse);
      const lit = Math.sin(v.time * urgency * 2) > 0;
      v.marker('held', holder.x, holder.z, 1.1, { color: 'danger', y: 0.02 });
      // Held out in front, below the name tag, so the bomb is never hidden behind it.
      const bx = holder.x + Math.sin(holder.yaw) * 0.75;
      const bz = holder.z + Math.cos(holder.yaw) * 0.75;
      v.ball('bomb', bx, bz, 0.5, { y: 0.7, color: 'dark' });
      v.ball('spark', bx, bz, 0.2, { y: 1.65, color: lit ? 'orange' : 'yellow' });
    }
    const name = holder ? (v.seats.find((s) => s.seat === holder.seat) || { name: 'Someone' }).name : null;
    v.hud({
      objective: 'Pass the bomb before the fuse ends.',
      alert: holder ? `${name} has the bomb` : state.players.filter((p) => p.out === null).length > 1 ? 'A new bomb is coming' : null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({ seat: p.seat, up: p.out === null, label: p === holder ? 'bomb' : p.lives > 1 ? `${p.lives} lives` : null })),
    });
  },

  effect(e, v) {
    if (e.kind === 'boom') {
      v.sound(e.out ? 'lose' : 'crack');
      v.burst(e.x, e.z, 'orange');
      v.burst(e.x, e.z, 'red');
    } else if (e.kind === 'pass') {
      v.sound('bump');
    } else v.sound('tick');
  },
});
