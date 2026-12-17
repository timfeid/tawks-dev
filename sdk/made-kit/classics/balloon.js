import { defineGame, ring, body, steer, dash, collide, keepInside, dist, seek, norm } from '@tawks/made-kit';

const HALF = 13;
const BALLOONS = 4;
const RUN = 8.5;
const DASH_S = 0.32;
const DASH_SPEED = RUN * 2.6;
const COOLDOWN_S = 2;
const POP_RANGE = 1.45;
const SAFE_S = 2.2;
const KNOCKBACK = 9;
const SECONDS = 80;

const halfFor = (n) => HALF * Math.sqrt(Math.max(1, n / 4));

export default defineGame({
  meta: {
    name: 'Balloon Brawl',
    players: [2, 8],
    controls: 'move_action',
    seconds: SECONDS,
    goal: 'Dash into rivals to burst their balloons',
    win: 'The last one with balloons wins',
    lose: 'Lose all four balloons and you are out',
    rules: 'Four balloons each, tied to your back. Press action to dash; a dash that catches someone bursts one of their balloons and shoves them away. After a hit you get a moment of safety.',
  },

  setup(ctx) {
    const half = halfFor(ctx.seats.length);
    const spots = ring(ctx.seats.length, half * 0.85, 0.6);
    return {
      half,
      players: ctx.seats.map((s, i) => ({
        seat: s.seat,
        ...body(spots[i].x, spots[i].z, { r: 0.55 * s.body.radius, mass: s.body.mass }),
        speed: s.body.speed,
        balloons: BALLOONS,
        dash: 0,
        cooldown: 0,
        safe: 0,
        out: null,
      })),
    };
  },

  tick(state, ctx) {
    const box = { w: state.half * 2, d: state.half * 2 };
    const alive = state.players.filter((p) => p.out === null);
    for (const p of state.players) {
      p.cooldown = Math.max(0, p.cooldown - ctx.dt);
      p.safe = Math.max(0, p.safe - ctx.dt);
      p.dash = Math.max(0, p.dash - ctx.dt);
    }
    for (const p of alive) {
      const input = ctx.input(p.seat);
      if (input.pressed('action') && p.cooldown === 0 && p.dash === 0) {
        const aim = Math.hypot(input.move.x, input.move.z) > 0.1 ? input.move : { x: p.vx, z: p.vz };
        dash(p, aim, DASH_SPEED * p.speed);
        p.dash = DASH_S;
        p.cooldown = COOLDOWN_S;
        ctx.emit({ kind: 'dash' });
      }
      if (p.dash > 0) {
        p.x += p.vx * ctx.dt;
        p.z += p.vz * ctx.dt;
      } else {
        steer(p, input.move, ctx.dt, { speed: RUN * p.speed, accel: 55, friction: 0.16 });
      }
      keepInside(p, box, { bounce: 0.3 });
    }
    collide(alive, { bounce: 0.3 });
    for (const p of alive) keepInside(p, box, { bounce: 0.3 });

    for (const hitter of alive) {
      if (hitter.dash === 0 || hitter.out !== null) continue;
      let mark = null;
      let best = Infinity;
      for (const p of alive) {
        if (p === hitter || p.out !== null || p.safe > 0) continue;
        const d = dist(hitter, p);
        if (d <= POP_RANGE + p.r && d < best) {
          best = d;
          mark = p;
        }
      }
      if (!mark) continue;
      mark.balloons -= 1;
      mark.safe = SAFE_S;
      const push = norm({ x: hitter.vx, z: hitter.vz });
      mark.vx += (push.x * KNOCKBACK) / mark.mass;
      mark.vz += (push.z * KNOCKBACK) / mark.mass;
      hitter.dash = 0;
      if (mark.balloons === 0) mark.out = ctx.time;
      ctx.emit({ kind: 'pop', x: mark.x, z: mark.z, out: mark.balloons === 0 });
    }

    const standing = state.players.filter((p) => p.out === null).length;
    if (standing <= 1 || ctx.time >= SECONDS) {
      const rank = (p) => p.balloons * 1000 + (p.out === null ? 999 : p.out);
      const sorted = state.players.slice().sort((a, b) => rank(b) - rank(a));
      const groups = [];
      let last = null;
      for (const p of sorted) {
        if (groups.length && rank(p) === last) groups[groups.length - 1].push(p.seat);
        else groups.push([p.seat]);
        last = rank(p);
      }
      ctx.end(groups);
    }
  },

  bot(state, seat, ctx) {
    const me = state.players.find((p) => p.seat === seat);
    if (me.out !== null) return {};
    const skill = ctx.skill(seat);
    let mark = null;
    let best = Infinity;
    for (const p of state.players) {
      if (p.seat === seat || p.out !== null) continue;
      const d = dist(me, p);
      if (d < best) {
        best = d;
        mark = p;
      }
    }
    if (!mark) return {};
    const chase = seek(me, mark, skill);
    // Back off while the dash recharges, then commit when close.
    let move = (me.cooldown > 0.2 || mark.safe > 0) && best < 6 ? { x: -chase.x, z: -chase.z } : chase;
    // Fewer rivals left means more time face to face, so each bot waits longer for its chance.
    const crowd = Math.min(1, state.players.filter((p) => p.out === null).length / 4);
    const close = best < POP_RANGE + 2.2 && mark.safe === 0;
    const fire = me.cooldown === 0 && ((close && ctx.rand() < (0.004 + skill * 0.01) * crowd) || (best > 5 && ctx.rand() < 0.003));
    if (fire) {
      const miss = (ctx.rand() - 0.5) * (2.4 - skill);
      const a = Math.atan2(move.x, move.z) + miss;
      move = { x: Math.sin(a), z: Math.cos(a) };
    }
    return { move, action: fire };
  },

  view(state, v) {
    v.ground('grass');
    v.camera.frame(state.half + 1, state.half + 1, 58);
    v.box('pen', 0, 0, state.half * 2 + 0.6, state.half * 2 + 0.6, { h: 0.1, y: -0.1, color: 'sand' });
    for (const p of state.players) {
      const pose = p.out !== null ? 'sad' : p.dash > 0 ? 'ride' : p.safe > 0 ? 'wave' : 'idle';
      v.player(p.seat, p, { pose, hidden: p.out !== null && v.time - p.out > 1.5 });
      for (let i = 0; i < p.balloons; i++) {
        const a = p.yaw + Math.PI + (i - (p.balloons - 1) / 2) * 0.5;
        v.ball(`b${p.seat}-${i}`, p.x + Math.sin(a) * 0.5, p.z + Math.cos(a) * 0.5, 0.32, {
          y: 1.9 + (i % 2) * 0.25,
          color: 'seat',
          seat: p.seat,
        });
      }
    }
    v.hud({
      objective: 'Dash into rivals to burst their balloons.',
      alert: null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({ seat: p.seat, up: p.out === null, label: p.out === null ? `${p.balloons} left` : null })),
    });
  },

  effect(e, v) {
    if (e.kind === 'pop') {
      v.sound(e.out ? 'lose' : 'pop');
      v.burst(e.x, e.z, 'red');
    } else v.sound('bump');
  },
});
