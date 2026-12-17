import { defineGame, rankBy } from '@tawks/made-kit';

// The course runs up the screen, from the start line near the camera to the finish far away.
const START = 38;
const FINISH = -38;
const CHECKPOINT = 0;
const SECONDS = 55;
const HALF = 11;
const RUN = 9;
const SIDESTEP = 6;
const CYCLE = 7;
const GREEN_S = 4.32;
// How far behind the start line a player may back up.
const BEHIND = 4;
const STILL = 0.12;

const isRed = (t) => t % CYCLE > GREEN_S;

export default defineGame({
  meta: {
    name: 'Red Light Rush',
    players: [2, 8],
    controls: 'move',
    seconds: SECONDS,
    goal: 'Run to the finish on green and freeze on red',
    win: 'First across the finish wins; otherwise whoever got furthest',
    rules: 'Run while the light is green. The moment it turns red, stop: moving on red sends you back to your last checkpoint, the start or the halfway line. The first one across the finish wins; when the clock runs out, whoever got furthest does.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    const size = Math.sqrt(Math.max(4, n) / 4);
    return {
      half: HALF * size,
      players: ctx.seats.map((s, i) => ({
        seat: s.seat,
        x: (i / Math.max(1, n - 1) - 0.5) * 14 * size,
        z: START,
        r: 0.55 * s.body.radius,
        yaw: Math.PI,
        checkpoint: START,
        finished: null,
        caught: 0,
        moving: false,
      })),
    };
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    const red = isRed(ctx.time);
    const edge = state.half - 1;
    for (const p of state.players) {
      p.caught = Math.max(0, p.caught - dt);
      p.moving = false;
      if (p.finished !== null) continue;
      const move = ctx.input(p.seat).move;
      const moving = Math.abs(move.x) + Math.abs(move.z) > STILL;
      if (red && moving) {
        if (p.z !== p.checkpoint) ctx.emit({ kind: 'caught', x: p.x, z: p.z });
        p.z = p.checkpoint;
        p.caught = 1;
        continue;
      }
      if (red) continue;
      p.moving = moving;
      p.z = Math.min(START + BEHIND, p.z + move.z * RUN * dt);
      p.x = Math.max(-edge, Math.min(edge, p.x + move.x * SIDESTEP * dt));
      if (p.z < CHECKPOINT) p.checkpoint = CHECKPOINT;
      if (p.z <= FINISH) {
        p.z = FINISH;
        p.finished = ctx.time;
        ctx.emit({ kind: 'finish', x: p.x, z: p.z });
      }
    }
    if (ctx.time >= SECONDS || state.players.every((p) => p.finished !== null)) {
      ctx.end(rankBy(state.players, (p) => (p.finished !== null ? 1000 - p.finished : START - p.z)));
    }
  },

  bot(state, seat, ctx) {
    const level = ctx.skill(seat);
    const phase = (ctx.time + ctx.dt) % CYCLE;
    // Leave a reaction delay at green, and stop just before the red boundary.
    const red = phase > 4.2 - (1 - level) * 0.12 || phase < (0.12 + (1 - level) * 0.85) * 0.3;
    if (red) return {};
    return { move: { x: (ctx.rand() * 2 - 1) * 0.3, z: -(0.62 + 0.38 * level) } };
  },

  view(state, v) {
    const red = isRed(v.time);
    const half = state.half;
    const length = START - FINISH;
    v.ground('grass');
    v.camera.frame(half + 2, 43, 58);
    v.box('track', 0, 0, half * 2, length + 6, { h: 0.1, y: -0.1, color: 'sand' });
    v.box('start', 0, START, half * 2, 0.5, { h: 0.03, color: 'snow' });
    v.box('checkpoint', 0, CHECKPOINT, half * 2, 0.5, { h: 0.03, color: 'yellow' });
    v.box('finish', 0, FINISH, half * 2, 0.8, { h: 0.03, color: 'dark' });
    v.box('post-l', -half - 0.6, FINISH, 0.4, 0.4, { h: 4, color: 'stone' });
    v.box('post-r', half + 0.6, FINISH, 0.4, 0.4, { h: 4, color: 'stone' });
    v.box('bar', 0, FINISH, half * 2 + 1.6, 0.4, { h: 0.4, y: 4, color: 'stone' });
    v.ball('lamp', 0, FINISH - 0.1, 1.1, { y: 4.4, color: red ? 'red' : 'green' });
    for (const p of state.players) {
      const pose = p.finished !== null ? 'cheer' : p.caught > 0 ? 'sad' : p.moving ? 'ride' : 'idle';
      v.player(p.seat, p, { pose, yaw: Math.PI });
    }
    v.hud({
      objective: 'Reach the finish. Freeze on red.',
      alert: red ? 'Red light: freeze' : 'Green light: run',
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({
        seat: p.seat,
        label: p.finished !== null ? 'home' : `${Math.round(Math.max(0, START - p.z))} m`,
      })),
    });
  },

  effect(e, v) {
    if (e.kind === 'caught') {
      v.sound('blocked');
      v.burst(e.x, e.z, 'red');
    } else if (e.kind === 'finish') {
      v.sound('win');
      v.burst(e.x, e.z, 'gold');
    }
  },
});
