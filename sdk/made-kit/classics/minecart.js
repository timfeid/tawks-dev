import { defineGame, shuffle, track } from '@tawks/made-kit';

const JUNCTIONS = 5;
const LIMIT = 50;
const MAX_SPEED = 12;
/** The long branch's loose rails cap a cart at this share of its top speed. */
const LOOSE = 0.6;
const CART_LENGTH = 2.4;
/** Closing faster than this is a crash; anything gentler just nudges along. */
const CRASH_SPEED = 2.5;
const KNOCK = 4;
const STUN = 1.2;
const GATE_GAP = 1.2;
const SIDING = 5;
const ACCEL = 6;
const BRAKE = 20;
const STRAIGHT = 14;
const SPAN = 20;
const FAST_BULGE = 3;
const SLOW_BULGE = 9.5;
const START_Z = 80;
const SAMPLES = 24;
/** After a crash the pair cannot crash again until they are rolling apart. */
const GRACE = STUN + 0.6;
const GAUGE = 0.9;

/**
 * The line: a straight, then a junction splitting into two branches that
 * meet again, and so on, ending on a straight run to the finish. Legs are
 * numbered in riding order: even legs are straights, odd legs the branch
 * pair after junction leg / 2. Only which branch is short is random, so the
 * state keeps just that and the line is rebuilt from it.
 */
function buildCourse(fast) {
  let z = START_Z;
  const straights = [];
  const branches = [];
  for (let junction = 0; junction <= JUNCTIONS; junction++) {
    straights.push(track([[0, z], [0, z - STRAIGHT]]));
    z -= STRAIGHT;
    if (junction === JUNCTIONS) break;
    const branch = (side) => {
      const bulge = side === fast[junction] ? FAST_BULGE : SLOW_BULGE;
      const out = side === 0 ? -1 : 1;
      const points = [];
      for (let i = 0; i <= SAMPLES; i++) {
        const t = i / SAMPLES;
        points.push([out * bulge * (1 - Math.cos(t * Math.PI * 2)) * 0.5, z - t * SPAN]);
      }
      return track(points);
    };
    branches.push([branch(0), branch(1)]);
    z -= SPAN;
  }
  return { straights, branches, fast };
}

const courses = new Map();
function courseOf(state) {
  const key = state.fast.join('');
  if (!courses.has(key)) courses.set(key, buildCourse(state.fast));
  return courses.get(key);
}

const lastLeg = () => JUNCTIONS * 2;
const legTrack = (course, leg, side) => (leg % 2 === 0 ? course.straights[leg / 2] : course.branches[(leg - 1) / 2][side]);
const legLength = (course, leg, side) => legTrack(course, leg, side).length;
const isSlow = (course, leg, side) => leg % 2 === 1 && course.fast[(leg - 1) / 2] !== side;
const rolling = (c) => c.released !== null && c.ride === null;
const sign = (v) => (v < -0.35 ? -1 : v > 0.35 ? 1 : 0);

function progress(course, cart) {
  if (cart.ride !== null) return 1;
  const length = Math.max(0.001, legLength(course, cart.leg, cart.side));
  return (cart.leg + Math.min(1, cart.along / length)) / (lastLeg() + 1);
}

/** How far ahead `front` is of `rear` along rails they share, if they do. */
function gap(course, front, rear) {
  const sameBranch = front.leg % 2 === 0 || front.side === rear.side;
  if (front.leg === rear.leg && sameBranch) return front.along - rear.along;
  if (front.leg % 2 === 0 && front.leg === rear.leg + 1) {
    const rest = legLength(course, rear.leg, rear.side) - rear.along;
    return front.along + Math.max(0, rest);
  }
  return null;
}

export default defineGame({
  meta: {
    name: 'Minecart Rush',
    players: [2, 8],
    controls: 'move',
    seconds: LIMIT,
    goal: 'Lean into each junction to take the short branch',
    win: 'The fastest ride from the gate to the end of the line wins',
    unused: ['up', 'left', 'right'],
    rules: 'Carts leave the gate one at a time and each rider is timed from their own start. Hold left or right before a junction to pick a branch; green flags mark the short way, and the long one winds out over loose rails. Ram a rival and you both get knocked back. Hold down to brake.',
  },

  setup(ctx) {
    const n = ctx.seats.length;
    return {
      fast: Array.from({ length: JUNCTIONS }, () => (ctx.rand() < 0.5 ? 0 : 1)),
      gate: shuffle(ctx.rand, ctx.seats.map((s) => s.seat)),
      siding: Math.ceil((SIDING * Math.max(n, 4)) / 4),
      nextRelease: 0,
      time: 0,
      placed: false,
      carts: ctx.seats.map((s) => {
        const delta = (s.body.radius - 1) / 0.22;
        return {
          seat: s.seat,
          pace: s.body.speed,
          accel: 1 - delta * 0.22,
          stun_k: 1 - delta * 0.27,
          leg: 0,
          side: 0,
          along: 0,
          speed: 0,
          lean: 0,
          stun: 0,
          grace: 0,
          released: null,
          ride: null,
          wrong: 0,
          crashes: 0,
          plan: null,
        };
      }),
    };
  },

  tick(state, ctx) {
    if (state.placed) return;
    const dt = ctx.dt;
    const course = courseOf(state);
    state.time += dt;
    const time = state.time;
    if (state.gate.length && time >= state.nextRelease) {
      // Hold the next cart while the one before still blocks the gate, but not for long.
      const blocked = time < state.nextRelease + GATE_GAP && state.carts.some((c) => rolling(c) && c.leg === 0 && c.along < CART_LENGTH * 1.5);
      if (!blocked) {
        const seat = state.gate.shift();
        state.carts.find((c) => c.seat === seat).released = time;
        state.nextRelease = time + GATE_GAP;
        ctx.emit({ kind: 'release', seat });
      }
    }
    for (const cart of state.carts) {
      if (!rolling(cart)) continue;
      const input = ctx.input(cart.seat);
      const lean = sign(input.move.x);
      if (lean !== 0) cart.lean = lean;
      cart.grace = Math.max(0, cart.grace - dt);
      if (cart.stun > 0) {
        cart.stun -= dt;
        cart.speed = 0;
        continue;
      }
      const top = (isSlow(course, cart.leg, cart.side) ? MAX_SPEED * LOOSE : MAX_SPEED) * cart.pace;
      if (input.move.z > 0.5) cart.speed = Math.max(0, cart.speed - BRAKE * dt);
      else if (cart.speed > top) cart.speed = Math.max(top, cart.speed - BRAKE * 0.5 * dt);
      else cart.speed = Math.min(top, cart.speed + ACCEL * cart.accel * dt);
      cart.along += cart.speed * dt;
      for (;;) {
        const length = legLength(course, cart.leg, cart.side);
        if (cart.along < length) break;
        if (cart.leg === lastLeg()) {
          cart.ride = time - cart.released;
          cart.along = length;
          ctx.emit({ kind: 'finish', seat: cart.seat, ride: cart.ride });
          break;
        }
        cart.along -= length;
        cart.leg += 1;
        if (cart.leg % 2 === 1) {
          const fast = course.fast[(cart.leg - 1) / 2];
          // Nobody leaning rides the switch as it is set, which is always against you.
          cart.side = cart.lean === -1 ? 0 : cart.lean === 1 ? 1 : 1 - fast;
          cart.lean = 0;
          const right = cart.side === fast;
          if (!right) cart.wrong += 1;
          ctx.emit({ kind: 'junction', seat: cart.seat, fast: right });
        }
      }
    }
    collide(state, ctx);
    if (time >= LIMIT || state.carts.every((c) => c.ride !== null)) {
      state.placed = true;
      const order = state.carts.slice().sort((a, b) => (a.ride ?? Infinity) - (b.ride ?? Infinity) || progress(course, b) - progress(course, a) || a.seat - b.seat);
      ctx.end(order.map((c) => [c.seat]));
    }
  },

  bot(state, seat, ctx) {
    const me = state.carts.find((c) => c.seat === seat);
    if (!me || !rolling(me)) return {};
    const course = courseOf(state);
    const skill = ctx.skill(seat);
    const move = { x: 0, z: -1 };
    if (me.leg % 2 === 0 && me.leg < lastLeg()) {
      const junction = me.leg / 2;
      if (!me.plan || me.plan[0] !== junction) {
        // A sharp bot nearly always reads the short branch; a clumsy one guesses about as often as it reads it.
        const fast = course.fast[junction];
        me.plan = [junction, ctx.rand() < 0.5 + skill * 0.48 ? fast : 1 - fast];
      }
      move.x = me.plan[1] === 0 ? -1 : 1;
    }
    // Ease off when a stalled cart sits close ahead, if quick enough to notice it.
    const blocked = state.carts.some((o) => {
      if (o.seat === seat || !rolling(o) || me.speed - o.speed <= CRASH_SPEED * 0.6) return false;
      const g = gap(course, o, me);
      return g !== null && g >= 0 && g < CART_LENGTH + me.speed * 0.5;
    });
    if (blocked && ctx.rand() < Math.max(0.05, skill)) move.z = 1;
    return { move };
  },

  view(state, v) {
    const course = courseOf(state);
    v.ground('sand');
    course.straights.forEach((t, i) => v.path(`s${i}`, t.points, { width: GAUGE, rails: true, color: 'stone' }));
    course.branches.forEach((pair, i) =>
      pair.forEach((t, side) => v.path(`b${i}-${side}`, t.points, { width: GAUGE, rails: true, color: course.fast[i] === side ? 'stone' : 'wood' })),
    );
    const sidingEnd = START_Z + state.siding * (CART_LENGTH + 0.5) + 1;
    v.path('siding', [[0, START_Z], [0, sidingEnd]], { width: GAUGE, rails: true, color: 'dark' });
    v.box('gate-l', -1.6, START_Z, 0.3, 0.3, { h: 2.4, color: 'red' });
    v.box('gate-r', 1.6, START_Z, 0.3, 0.3, { h: 2.4, color: 'red' });
    v.box('gate-top', 0, START_Z, 3.5, 0.3, { h: 0.3, y: 2.4, color: state.gate.length ? 'red' : 'green' });
    const end = course.straights[course.straights.length - 1].points[1];
    v.box('buffer', 0, end.z - 0.8, 2.2, 0.6, { h: 1.1, color: 'yellow' });
    course.fast.forEach((side, i) => {
      const { x, z } = course.branches[i][side].points[3];
      const out = side === 0 ? -1.4 : 1.4;
      v.box(`pole${i}`, x + out, z, 0.12, 0.12, { h: 2.2, color: 'light' });
      v.box(`flag${i}`, x + out + (side === 0 ? -0.35 : 0.35), z, 0.7, 0.05, { h: 0.45, y: 1.7, color: 'green' });
    });
    const queue = state.gate;
    let leader = state.carts[0];
    for (const cart of state.carts) {
      let x = 0;
      let z = START_Z;
      let yaw = Math.PI;
      if (cart.released === null) {
        z = START_Z + (CART_LENGTH + 0.5) * (queue.indexOf(cart.seat) + 1);
      } else {
        const at = legTrack(course, cart.leg, cart.side).at(cart.along);
        x = at.x;
        z = at.z;
        yaw = at.yaw;
      }
      if (progress(course, cart) > progress(course, leader)) leader = cart;
      v.box(`cart${cart.seat}`, x, z, 1.3, CART_LENGTH * 0.85, { h: 0.75, y: 0.2, yaw, color: 'seat', seat: cart.seat });
      const pose = cart.ride !== null ? 'cheer' : cart.stun > 0 ? 'sad' : 'sit';
      v.player(cart.seat, { x, z, r: 0.5, yaw }, { pose, y: 0.55 });
    }
    v.camera.follow(leader.seat, { half: 16, pitch: 52, viewer: true });
    v.hud({
      objective: 'Take the short branch at every junction: green flags mark it',
      timer: Math.max(0, LIMIT - state.time),
      scores: state.carts.map((c) => ({
        seat: c.seat,
        label: c.ride !== null ? `${c.ride.toFixed(1)} s` : c.released === null ? 'At the gate' : `${Math.round(progress(course, c) * 100)}%`,
      })),
      notes: state.carts.map((c) => ({
        seat: c.seat,
        text:
          c.ride !== null
            ? `Finished in ${c.ride.toFixed(1)} s`
            : c.released === null
              ? 'Waiting at the gate'
              : c.stun > 0
                ? 'Crashed! Back on the rails in a moment'
                : `Ride ${(state.time - c.released).toFixed(1)} s. Hold left or right for the next junction`,
      })),
    });
  },

  effect(e, v) {
    if (e.kind === 'crash') v.sound('crack');
    else if (e.kind === 'junction') v.sound(e.fast ? 'confirm' : 'blocked');
    else if (e.kind === 'release') v.sound('tick');
    else if (e.kind === 'finish') v.sound('bell');
  },
});

function collide(state, ctx) {
  const course = courseOf(state);
  const carts = state.carts;
  for (let i = 0; i < carts.length; i++) {
    for (let j = 0; j < carts.length; j++) {
      const front = carts[i];
      const rear = carts[j];
      if (i === j || !rolling(front) || !rolling(rear)) continue;
      const g = gap(course, front, rear);
      if (g === null || g < 0 || g >= CART_LENGTH) continue;
      const crash = rear.speed - front.speed > CRASH_SPEED && front.grace <= 0 && rear.grace <= 0;
      const shared = front.leg === rear.leg;
      if (crash) {
        for (const cart of [front, rear]) {
          cart.along = Math.max(0, cart.along - KNOCK);
          cart.speed = 0;
          cart.stun = STUN * cart.stun_k;
          cart.grace = GRACE;
          cart.crashes += 1;
        }
        if (shared) rear.along = Math.max(0, Math.min(rear.along, front.along - CART_LENGTH));
        ctx.emit({ kind: 'crash', a: rear.seat, b: front.seat });
      } else {
        // Too gentle to crash: the rear cart buffers up behind.
        rear.speed = Math.min(rear.speed, front.speed);
        if (shared) rear.along = Math.max(0, Math.min(rear.along, front.along - CART_LENGTH));
      }
    }
  }
}
