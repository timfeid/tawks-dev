import { defineGame, clamp } from '@tawks/made-kit';

const TRACK_HALF = 11;
const START_Z = 38;
const FINISH_Z = -38;
const SECONDS = 55;
/** The lights count down before the start, as every Tawkathon bout does. */
const GET_SET = 3;
const MIN_PUMP_GAP = 0.075;
const MAX_PUMP_GAP = 0.72;
const PUMP_SPEED = 2.25;
const MAX_SPEED = 13.5;
const COAST_DRAG = 1.45;
const STEER_SPEED = 9;
const BOOSTS = [[-5.5, 17], [5.5, 2], [-4, -15], [4.5, -29]];
const MUD = [[0, 9, 3], [-5, -7, 2.6], [5, -23, 2.4]];

const crowd = (n) => Math.sqrt(Math.max(n, 4) / 4);

export default defineGame({
  meta: {
    name: 'Rocker Rally',
    players: [2, 8],
    controls: 'move',
    seconds: SECONDS + GET_SET,
    goal: 'Pump up and down to build speed and steer onto the boost pads',
    win: 'First over the finish line wins',
    unused: ['up', 'down'],
    rules: 'Tap up and down in turn to pump your spring racer along; a steady rhythm builds speed and a missed beat costs it. Left and right steer. Yellow pads boost you, mud slows you down.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    const size = crowd(n);
    return {
      size,
      half: TRACK_HALF * size,
      boosts: BOOSTS.map(([x, z]) => [x * size, z]),
      mud: MUD.map(([x, z, r]) => [x * size, z, r * size]),
      racers: ctx.seats.map((s, i) => ({
        seat: s.seat,
        x: ((i + 0.5) / n - 0.5) * 14 * size,
        z: START_Z,
        speed: 0,
        bounce: 0,
        finished: null,
        radius: s.body.radius,
        mass: s.body.mass,
        pace: s.body.speed,
        side: 0,
        last: -10,
        boosted: 0,
      })),
      bots: {},
      placed: false,
    };
  },

  tick(state, ctx) {
    if (state.placed || ctx.time < GET_SET) return;
    const time = ctx.time - GET_SET;
    let place = state.racers.filter((r) => r.finished !== null).length;
    for (const r of state.racers) {
      if (r.finished !== null) continue;
      const input = ctx.input(r.seat);
      const top = MAX_SPEED * r.pace;
      // Up and down, alternated, pump the racer; left and right steer it.
      const side = input.pressed('up') ? -1 : input.pressed('down') ? 1 : 0;
      if (side !== 0 && side !== r.side) {
        const since = time - r.last;
        if (r.last < 0) r.last = time;
        else if (since >= MIN_PUMP_GAP && since <= MAX_PUMP_GAP) {
          r.speed = Math.min(top, r.speed + PUMP_SPEED * r.mass);
          r.bounce = 1;
          r.last = time;
        } else if (since > MAX_PUMP_GAP) r.last = time;
      }
      if (side !== 0) r.side = side;
      const reach = state.half - 0.7 * r.radius;
      r.x = clamp(r.x + clamp(input.move.x, -1, 1) * STEER_SPEED * r.pace * ctx.dt, -reach, reach);
      state.boosts.forEach(([x, z], i) => {
        if (!(r.boosted & (1 << i)) && Math.abs(r.z - z) < 0.75 && Math.abs(r.x - x) < 2 * r.radius) {
          r.boosted |= 1 << i;
          r.speed = Math.min(top + 2, r.speed + 4.2);
          ctx.emit({ kind: 'boost', x, z });
        }
      });
      const muddy = state.mud.some(([x, z, rad]) => (r.x - x) ** 2 + (r.z - z) ** 2 < rad * rad);
      r.speed *= Math.exp(-(COAST_DRAG * (2 - r.mass) + (muddy ? 3.2 : 0)) * ctx.dt);
      r.z -= r.speed * ctx.dt;
      r.bounce = Math.max(0, r.bounce - ctx.dt * 4);
      if (r.z <= FINISH_Z) {
        r.z = FINISH_Z;
        r.finished = time;
        place += 1;
        ctx.emit({ kind: 'finish', seat: r.seat, place });
      }
    }
    if (time >= SECONDS || state.racers.every((r) => r.finished !== null)) {
      state.placed = true;
      const rank = (r) => (r.finished !== null ? 10000 - r.finished : START_Z - r.z);
      ctx.end(state.racers.slice().sort((a, b) => rank(b) - rank(a) || a.seat - b.seat).map((r) => [r.seat]));
    }
  },

  bot(state, seat, ctx) {
    const me = state.racers.find((r) => r.seat === seat);
    if (!me || me.finished !== null || ctx.time < GET_SET) return {};
    const brain = (state.bots[seat] ??= { side: -1, wait: 0.05, lane: 0 });
    brain.wait -= ctx.dt;
    if (brain.wait <= 0) {
      brain.side = brain.side > 0 ? -1 : 1;
      brain.wait = 0.12 + ctx.rand() * 0.09 + (1 - ctx.skill(seat)) * 0.16;
    }
    if (ctx.rand() < Math.min(0.15, ctx.dt * 0.9)) {
      let best = null;
      for (const pad of state.boosts) if (!best || Math.abs(pad[1] - me.z) < Math.abs(best[1] - me.z)) best = pad;
      brain.lane = best ? best[0] : 0;
    }
    return { move: { x: clamp((brain.lane - me.x) / 4, -1, 1), z: brain.side } };
  },

  view(state, v) {
    const half = state.half;
    v.ground('grass');
    v.camera.frame(half + 2, 43, 58);
    v.box('track', 0, 0, half * 2, START_Z - FINISH_Z + 8, { h: 0.06, y: -0.05, color: 'sand' });
    v.box('rail-l', -half - 0.3, 0, 0.4, START_Z - FINISH_Z + 8, { h: 0.6, color: 'red' });
    v.box('rail-r', half + 0.3, 0, 0.4, START_Z - FINISH_Z + 8, { h: 0.6, color: 'red' });
    v.box('start', 0, START_Z + 0.6, half * 2, 0.5, { h: 0.08, color: 'light' });
    const squares = Math.max(4, Math.round(half));
    for (let i = 0; i < squares; i++) {
      const w = (half * 2) / squares;
      v.box(`finish${i}`, -half + w * (i + 0.5), FINISH_Z - 0.4, w, 0.8, { h: 0.08, color: i % 2 ? 'dark' : 'light' });
    }
    state.boosts.forEach(([x, z], i) => v.disc(`boost${i}`, x, z, 1.6, { height: 0.08, color: 'yellow' }));
    state.mud.forEach(([x, z, r], i) => v.disc(`mud${i}`, x, z, r, { height: 0.05, color: 'wood' }));
    for (const r of state.racers) {
      v.player(r.seat, { x: r.x, z: r.z, r: 0.55 * r.radius, yaw: Math.PI }, { pose: r.finished !== null ? 'cheer' : 'ride', y: r.bounce * 0.35 });
    }
    const ranked = state.racers.slice().sort((a, b) => (a.finished ?? Infinity) - (b.finished ?? Infinity) || a.z - b.z);
    v.hud({
      objective: 'Pump up and down to build speed, steer onto boosts',
      alert: v.time < GET_SET ? `Get set: ${Math.ceil(GET_SET - v.time)}` : null,
      timer: Math.max(0, SECONDS - Math.max(0, v.time - GET_SET)),
      scores: state.racers.map((r) => ({
        seat: r.seat,
        label: r.finished !== null ? `Finished ${ordinal(ranked.indexOf(r) + 1)}` : `${Math.round(((START_Z - r.z) / (START_Z - FINISH_Z)) * 100)}%`,
      })),
    });
  },

  effect(e, v) {
    if (e.kind === 'boost') {
      v.sound('power');
      v.burst(e.x, e.z, 'yellow');
    } else if (e.kind === 'finish') v.sound(e.place === 1 ? 'win' : 'bell');
  },
});

function ordinal(n) {
  return n === 1 ? '1st' : n === 2 ? '2nd' : n === 3 ? '3rd' : `${n}th`;
}
