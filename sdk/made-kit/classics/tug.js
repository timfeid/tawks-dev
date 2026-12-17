import { defineGame } from '@tawks/made-kit';

const PIT_HALF = 2.4;
// How far the knot travels before the other side is over the water.
const BRINK = 4.5;
const DOCK_END = 11;
const DOCK_HALF_Z = 3.5;
const SECONDS = 50;
// The front pair of hands, and the gap back to the next pair.
const GRIP = 3;
const SPACING = 1.2;
// A heave counts when it alternates and keeps the rhythm; a longer gap takes up the slack instead.
const MAX_GAP = 0.8;
// Faster than this is a macro, not hands; a short burst over it still counts.
const MAX_RATE = 20;
const BURST = 3;
const STEP = 0.08;
const SPLASH_S = 1.5;
const FALL = 11;
const WATER_Y = -3.2;
const SIDES = ['Red', 'Blue'];
// How far a puller throws their weight back on a heave.
const LEAN = 0.5;
// Each side walks up from the back of its dock to take hold.
const WALK_IN_S = 1.2;
const WALK_IN_M = 2.5;

// Red stands at the negative end of the rope.
const direction = (team) => (team === 0 ? -1 : 1);

/** The hand a player just used: the stick (or A and D) leaning left or right, or one of the two buttons. */
function handsPressed(p, input) {
  const hands = [];
  const x = input.move.x;
  const side = x < -(p.side === -1 ? 0.3 : 0.5) ? -1 : x > (p.side === 1 ? 0.3 : 0.5) ? 1 : 0;
  if (side !== 0 && side !== p.side) hands.push(side < 0 ? 'left' : 'right');
  p.side = side;
  if (input.pressed('action')) hands.push('action');
  if (input.pressed('alt')) hands.push('alt');
  return hands;
}

/** Takes one press; it pays only when it alternates and keeps the rhythm. */
function take(p, hand, now) {
  if (p.last === hand) return false;
  p.last = hand;
  p.budget = Math.min(BURST, p.budget + (now - p.refilled) * MAX_RATE * p.speed * p.speed);
  p.refilled = now;
  const since = now - p.lastPress;
  p.lastPress = now;
  if (since > MAX_GAP || p.budget < 1) return false;
  p.budget -= 1;
  p.heaves += 1;
  p.pull = 1;
  return true;
}

function lineUp(state) {
  for (const p of state.players) p.x = state.rope + direction(p.team) * (GRIP + p.slot * SPACING);
}

export default defineGame({
  meta: {
    name: 'Tug of War',
    players: [2, 8],
    controls: 'move_action',
    seconds: SECONDS + 5,
    unused: ['up', 'down', 'left', 'right'],
    goal: 'Alternate your presses to heave the rope to your side',
    win: 'Drag the other side into the water, or lead when the clock runs out',
    lose: 'Your side goes in the water',
    rules: 'Two sides, one rope over the water. Alternate two keys to heave: A and D, or the stick left and right, or Space and Shift. The same key twice does nothing, and a long pause takes up the slack. Haul the knot four and a half metres your way and the other side goes in.',
  },

  setup(ctx) {
    const counts = [0, 0];
    const players = ctx.seats.map((s, i) => {
      const team = i % 2;
      const slot = counts[team]++;
      return {
        seat: s.seat,
        team,
        slot,
        x: 0,
        z: slot % 2 === 0 ? -0.45 : 0.45,
        y: 0,
        r: 0.55 * s.body.radius,
        force: 1 + (s.body.mass - 1) * 0.5,
        speed: s.body.speed,
        heaves: 0,
        pull: 0,
        side: 0,
        last: null,
        lastPress: -10,
        budget: BURST,
        refilled: 0,
      };
    });
    const state = {
      rope: 0,
      sides: counts,
      half: DOCK_END * Math.sqrt(Math.max(4, ctx.seats.length) / 4),
      dunked: null,
      splash: 0,
      brains: {},
      players,
    };
    lineUp(state);
    return state;
  },

  tick(state, ctx) {
    const dt = ctx.dt;
    if (state.dunked !== null) {
      // The rope snaps over and the losing side drops in.
      const loser = state.dunked;
      state.splash -= dt;
      const target = direction(1 - loser) * BRINK;
      state.rope += Math.max(-10 * dt, Math.min(10 * dt, target - state.rope));
      lineUp(state);
      for (const p of state.players) {
        p.pull = 0;
        if (p.team === loser) p.y = Math.max(WATER_Y, p.y - FALL * dt);
      }
      if (state.splash <= 0) {
        const groups = [1 - loser, loser].map((team) => state.players.filter((p) => p.team === team).map((p) => p.seat));
        ctx.end(groups.filter((g) => g.length));
      }
      return;
    }
    const now = ctx.time;
    for (const p of state.players) {
      for (const hand of handsPressed(p, ctx.input(p.seat))) {
        if (!take(p, hand, now)) continue;
        // Every side hauls at the pace of one pair of hands, so being outnumbered still leaves you a rope.
        const share = (STEP * p.force) / Math.max(1, state.sides[p.team]);
        state.rope = Math.max(-BRINK, Math.min(BRINK, state.rope + direction(p.team) * share));
      }
      p.pull = Math.max(0, p.pull - dt * 3);
    }
    lineUp(state);
    let loser = null;
    if (Math.abs(state.rope) >= BRINK) loser = state.rope < 0 ? 1 : 0;
    else if (now >= SECONDS) {
      if (Math.abs(state.rope) > 0.05) loser = state.rope < 0 ? 1 : 0;
      else {
        const heaves = [0, 0];
        for (const p of state.players) heaves[p.team] += p.heaves;
        loser = heaves[0] >= heaves[1] ? 1 : 0;
      }
    }
    if (loser !== null) {
      state.dunked = loser;
      state.splash = SPLASH_S;
      for (const p of state.players) if (p.team === loser) ctx.emit({ kind: 'splash', x: p.x, z: p.z });
    }
  },

  bot(state, seat, ctx) {
    if (state.dunked !== null) return {};
    const me = state.players.find((p) => p.seat === seat);
    const brain = state.brains[seat] || (state.brains[seat] = { side: -1, next: 0.05 });
    brain.next -= ctx.dt;
    if (brain.next > 0) return {};
    const skill = ctx.skill(seat);
    brain.side = -brain.side;
    // A fumbled beat drops out of the rhythm window, so a clumsy bot pulls at a believable stutter.
    const fumbled = ctx.rand() < (1 - skill) * 0.55 * 0.35;
    brain.next = (0.14 + ctx.rand() * 0.08 + (1 - skill) * 0.16 + (fumbled ? 0.55 : 0)) / Math.pow(me.speed, 0.7);
    return brain.side > 0 ? { action: true } : { alt: true };
  },

  view(state, v) {
    v.water();
    v.camera.frame(state.half + 1.5, DOCK_HALF_Z + 4, 44);
    const dock = state.half - PIT_HALF;
    v.box('dock-red', -(PIT_HALF + dock / 2), 0, dock, DOCK_HALF_Z * 2, { h: 0.5, y: -0.5, color: 'wood' });
    v.box('dock-blue', PIT_HALF + dock / 2, 0, dock, DOCK_HALF_Z * 2, { h: 0.5, y: -0.5, color: 'wood' });
    v.box('post-red', -state.half + 0.4, 0, 0.5, 0.5, { h: 1.6, color: 'red' });
    v.box('post-blue', state.half - 0.4, 0, 0.5, 0.5, { h: 1.6, color: 'blue' });
    const reach = GRIP + SPACING * Math.max(state.sides[0], state.sides[1]) + 1;
    v.box('rope', state.rope, 0, reach * 2, 0.12, { h: 0.12, y: 0.95, color: 'sand' });
    v.ball('knot', state.rope, 0, 0.3, { y: 0.8, color: state.rope < -0.3 ? 'red' : state.rope > 0.3 ? 'blue' : 'snow' });
    v.marker('brink-red', -BRINK, 0, 0.35, { color: 'red', y: 0.02 });
    v.marker('brink-blue', BRINK, 0, 0.35, { color: 'blue', y: 0.02 });
    for (const p of state.players) {
      const away = direction(p.team);
      const out = state.dunked === p.team;
      const behind = Math.max(0, 1 - v.time / WALK_IN_S) * WALK_IN_M * away;
      v.player(p.seat, { x: p.x + p.pull * away * LEAN + behind, z: p.z, r: p.r }, {
        pose: out ? 'fall' : v.time < WALK_IN_S ? 'idle' : 'ride',
        y: p.y,
        yaw: -away * (Math.PI / 2),
        hidden: out && p.y <= WATER_Y,
      });
    }
    const lead = Math.abs(state.rope) < 0.3 ? 'Dead even' : `${state.rope < 0 ? SIDES[0] : SIDES[1]} ahead by ${Math.abs(state.rope).toFixed(1)} m`;
    v.hud({
      objective: 'Alternate A and D to heave the rope.',
      alert: state.dunked !== null ? `${SIDES[state.dunked]} go in the water` : Math.abs(state.rope) > BRINK * 0.7 ? `${SIDES[state.rope < 0 ? 1 : 0]} are on the edge` : null,
      timer: Math.max(0, SECONDS - v.time),
      scores: state.players.map((p) => ({ seat: p.seat, score: p.heaves, up: state.dunked !== p.team, label: SIDES[p.team] })),
      meter: { label: lead, value: 0.5 - state.rope / (BRINK * 2), color: state.rope > 0.3 ? 'blue' : 'red' },
    });
  },

  effect(e, v) {
    if (e.kind === 'splash') {
      v.sound('splash');
      v.burst(e.x, e.z, 'water');
    }
  },
});
