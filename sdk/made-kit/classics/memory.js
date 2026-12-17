import { defineGame, clamp } from '@tawks/made-kit';

const SIDE = 3;
const TILES = SIDE * SIDE;
const SPACING = 5;
const TILE_HALF = 2;
const BOARD_HALF = 9.5;
const FIRST_LENGTH = 3;
const LIGHT_ON = 0.4;
const LIGHT_GAP = 0.12;
const LEAD_IN = 0.8;
const BREAK = 1.2;
const MAX_ROUNDS = 7;
const WALK = 11;
const STOMP_S = 0.25;
const CORNERS = [[-1, -1], [1, 1], [1, -1], [-1, 1], [0, -1], [0, 1], [-1, 0], [1, 0]];

const crowd = (n) => Math.sqrt(Math.max(n, 4) / 4);
const recallSeconds = (length) => 4 + length * 1.5;
const showSeconds = (length) => LEAD_IN + length * (LIGHT_ON + LIGHT_GAP);
const centre = (tile, size) => [((tile % SIDE) - 1) * SPACING * size, (Math.floor(tile / SIDE) - 1) * SPACING * size];

/** The tile under a point on the board for four; a wider stance forgives a stomp a little farther out. */
function tileAt(x, z, radius) {
  const half = TILE_HALF + (radius - 1) * 1.5;
  const index = (v) => {
    const slot = Math.round(v / SPACING);
    return Math.abs(slot) > 1 || Math.abs(v - slot * SPACING) > half ? null : slot + 1;
  };
  const row = index(z);
  const col = index(x);
  return row === null || col === null ? null : row * SIDE + col;
}

function nextTile(rand, last) {
  for (;;) {
    const tile = Math.floor(rand() * TILES);
    if (tile !== last) return tile;
  }
}

/** How likely a bot is to misremember the step at `index`: past what it can hold in its head it slips a lot. */
function slip(skill, index) {
  const span = 3 + skill ** 3 * 7;
  const base = 0.01 + (1 - skill) * 0.04;
  return index >= span ? base + 0.35 : base;
}

/** The tile lit right now, while the sequence is being shown. */
function lit(state) {
  if (state.phase !== 'show' || state.clock < LEAD_IN) return null;
  const into = state.clock - LEAD_IN;
  const slot = Math.floor(into / (LIGHT_ON + LIGHT_GAP));
  return into - slot * (LIGHT_ON + LIGHT_GAP) < LIGHT_ON ? (state.sequence[slot] ?? null) : null;
}

const playing = (w) => w.out === null && !w.done;

export default defineGame({
  meta: {
    name: 'Memory Tiles',
    players: [2, 8],
    controls: 'move_action',
    seconds: 150,
    goal: 'Watch the tiles light up, then walk them back in order and stomp each one',
    win: 'The last one still walking the sequence wins',
    lose: 'Stomp a wrong tile, or run out of time, and you are out',
    rules: 'A three by three grid lights a sequence. When it goes dark, walk onto each tile in the same order and press action to stomp it. The sequence grows by one tile every round. Small builds move faster; broad builds have a wider stomp.',
  },

  setup(ctx) {
    const size = crowd(ctx.seats.length);
    // Far enough in from the rim that every way is open from the start.
    const start = BOARD_HALF * size - 3.6;
    const sequence = [];
    for (let i = 0; i < FIRST_LENGTH; i++) sequence.push(nextTile(ctx.rand, sequence[sequence.length - 1]));
    return {
      size,
      sequence,
      round: 1,
      phase: 'show',
      clock: 0,
      shown: 0,
      placed: false,
      walkers: ctx.seats.map((s, i) => {
        const [cx, cz] = CORNERS[i % CORNERS.length];
        return { seat: s.seat, x: cx * start, z: cz * start, radius: s.body.radius, pace: s.body.speed, progress: 0, done: false, out: null, stompAt: -1, plan: null, wait: 0 };
      }),
    };
  },

  tick(state, ctx) {
    if (state.placed) return;
    const dt = ctx.dt;
    state.clock += dt;
    const half = BOARD_HALF * state.size;
    for (const w of state.walkers) {
      if (w.out !== null) continue;
      const input = ctx.input(w.seat);
      const pace = WALK * w.pace;
      w.x = clamp(w.x + input.move.x * pace * dt, -half, half);
      w.z = clamp(w.z + input.move.z * pace * dt, -half, half);
      if (!input.pressed('action')) continue;
      w.stompAt = ctx.time;
      if (state.phase !== 'recall' || w.done) continue;
      const tile = tileAt(w.x / state.size, w.z / state.size, w.radius);
      if (tile === null) continue;
      const wanted = state.sequence[w.progress];
      if (tile === wanted) {
        w.progress += 1;
        ctx.emit({ kind: 'stomp', seat: w.seat, tile });
        if (w.progress === state.sequence.length) {
          w.done = true;
          ctx.emit({ kind: 'done', seat: w.seat });
        }
      } else {
        w.out = [state.round, w.progress];
        ctx.emit({ kind: 'wrong', seat: w.seat, tile, wanted });
      }
    }

    const enter = (phase) => {
      state.phase = phase;
      state.clock = 0;
    };
    if (state.phase === 'show') {
      while (state.shown < state.sequence.length && state.clock >= LEAD_IN + state.shown * (LIGHT_ON + LIGHT_GAP)) {
        ctx.emit({ kind: 'light', tile: state.sequence[state.shown] });
        state.shown += 1;
      }
      if (state.clock >= showSeconds(state.sequence.length)) {
        enter('recall');
        ctx.emit({ kind: 'go' });
      }
    } else if (state.phase === 'recall') {
      if (!state.walkers.some(playing) || state.clock >= recallSeconds(state.sequence.length)) {
        for (const w of state.walkers.filter(playing)) {
          w.out = [state.round, w.progress];
          ctx.emit({ kind: 'timeout', seat: w.seat });
        }
        const left = state.walkers.filter((w) => w.out === null).length;
        if (left <= 1 || state.round >= MAX_ROUNDS) return settle(state, ctx);
        ctx.emit({ kind: 'survived', left });
        enter('break');
      }
    } else if (state.clock >= BREAK) {
      state.round += 1;
      state.sequence.push(nextTile(ctx.rand, state.sequence[state.sequence.length - 1]));
      state.shown = 0;
      for (const w of state.walkers) {
        w.progress = 0;
        w.done = false;
        w.plan = null;
      }
      enter('show');
    }
  },

  bot(state, seat, ctx) {
    const me = state.walkers.find((w) => w.seat === seat);
    if (!me || state.phase !== 'recall' || !playing(me)) return {};
    const skill = ctx.skill(seat);
    if (!me.plan || me.plan[0] !== me.progress) {
      const right = state.sequence[me.progress];
      me.plan = [me.progress, ctx.rand() < slip(skill, me.progress) ? nextTile(ctx.rand, right) : right];
      me.wait = 0.1 + (1 - skill) * 0.3;
    }
    if (me.wait > 0) {
      me.wait -= ctx.dt;
      return {};
    }
    const [tx, tz] = centre(me.plan[1], state.size);
    const dx = tx - me.x;
    const dz = tz - me.z;
    const far = Math.hypot(dx, dz);
    if (far < 0.6) return { action: true };
    const pace = (0.62 + skill * 0.38) * Math.min(1, far);
    return { move: { x: (dx / far) * pace, z: (dz / far) * pace } };
  },

  view(state, v) {
    const size = state.size;
    const half = BOARD_HALF * size;
    const on = lit(state);
    v.ground('stone');
    v.camera.frame(half + 1.5, half + 1.5, 62);
    v.box('board', 0, 0, half * 2 + 1, half * 2 + 1, { h: 0.12, y: -0.12, color: 'dark' });
    const recalling = state.phase === 'recall';
    for (let tile = 0; tile < TILES; tile++) {
      const [x, z] = centre(tile, size);
      const w = TILE_HALF * 2 * size;
      v.box(`tile${tile}`, x, z, w, w, { h: tile === on ? 0.35 : 0.2, color: tile === on ? 'yellow' : recalling ? 'blue' : 'stone' });
    }
    for (const w of state.walkers) {
      const out = w.out !== null;
      const pose = out ? 'sad' : w.done ? 'cheer' : v.time - w.stompAt < STOMP_S ? 'play' : 'idle';
      v.player(w.seat, { x: w.x, z: w.z, r: 0.55 * w.radius }, { pose, hidden: out && state.phase !== 'recall' });
      if (!out && recalling && !w.done) v.marker(`m${w.seat}`, w.x, w.z, 0.9 + w.progress * 0.15, { color: 'seat', seat: w.seat });
    }
    const length = state.sequence.length;
    v.hud({
      objective:
        state.phase === 'show' ? `Watch the ${length} tiles light up` : state.phase === 'recall' ? 'Walk them back in order: step on each tile and stomp' : 'Well remembered. One more tile next round',
      alert: state.phase === 'recall' ? `Round ${state.round}: ${length} tiles` : null,
      timer: state.phase === 'recall' ? Math.max(0, recallSeconds(length) - state.clock) : null,
      scores: state.walkers.map((w) => ({
        seat: w.seat,
        up: w.out === null,
        label: w.out !== null ? `Out in round ${w.out[0]}` : w.done ? 'Done' : state.phase === 'recall' ? `${w.progress} of ${length}` : `Round ${state.round}`,
      })),
    });
  },

  effect(e, v) {
    if (e.kind === 'light') v.sound('tick');
    else if (e.kind === 'stomp') v.sound('thud');
    else if (e.kind === 'done') v.sound('coin');
    else if (e.kind === 'wrong' || e.kind === 'timeout') v.sound('lose');
    else if (e.kind === 'go') v.sound('bell');
  },
});

/** Survivors first, then whoever went out latest, then whoever got furthest into the round they went out in. */
function settle(state, ctx) {
  state.placed = true;
  const length = state.sequence.length;
  const key = (w) => (w.out === null ? [Infinity, length] : w.out);
  const order = state.walkers.slice().sort((a, b) => key(b)[0] - key(a)[0] || key(b)[1] - key(a)[1]);
  const groups = [];
  let last = null;
  for (const w of order) {
    const k = key(w);
    if (last && last[0] === k[0] && last[1] === k[1]) groups[groups.length - 1].push(w.seat);
    else groups.push([w.seat]);
    last = k;
  }
  ctx.end(groups);
}
