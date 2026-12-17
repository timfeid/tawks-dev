import test from 'node:test';
import assert from 'node:assert/strict';
import { drift, ring, rankOuts, rankBy, collide, body, steer, createView, diffFrame, applyFrame, seeded, defineGame } from '../src/core.js';
import { createRunner } from '../src/runner.js';
import thinIce from '../examples/thin-ice.js';

test('ring spaces points on the circle', () => {
  const pts = ring(4, 5);
  assert.equal(pts.length, 4);
  for (const p of pts) assert.ok(Math.abs(Math.hypot(p.x, p.z) - 5) < 1e-9);
});

test('rankOuts puts survivors first and later outs higher, with ties', () => {
  const players = [
    { seat: 1, out: 3 },
    { seat: 2, out: null },
    { seat: 3, out: 7 },
    { seat: 4, out: 3 },
  ];
  assert.deepEqual(rankOuts(players), [[2], [3], [1, 4]]);
  assert.deepEqual(rankBy([{ seat: 1, s: 2 }, { seat: 2, s: 5 }], 's'), [[2], [1]]);
});

test('collide separates overlapping bodies', () => {
  const a = body(0, 0, { r: 1 });
  const b = body(0.5, 0, { r: 1 });
  collide([a, b]);
  assert.ok(b.x - a.x >= 2 - 1e-9);
});

test('steer moves towards the stick and stops without it', () => {
  const b = body(0, 0);
  for (let i = 0; i < 60; i++) steer(b, { x: 1, z: 0 }, 1 / 60, { speed: 5, accel: 50 });
  assert.ok(Math.abs(b.vx - 5) < 1e-9);
  for (let i = 0; i < 120; i++) steer(b, null, 1 / 60, { speed: 5, accel: 50 });
  assert.equal(b.vx, 0);
});

test('the view refuses unknown colors and duplicate ids', () => {
  const v = createView();
  assert.throws(() => v.disc('a', 0, 0, 1, { color: 'chartreuse' }), /unknown color/);
  v.disc('a', 0, 0, 1);
  assert.throws(() => v.disc('a', 0, 0, 1), /used twice/);
  assert.throws(() => v.box('b', NaN, 0, 1, 1), /finite/);
});

test('a delta rebuilds the next frame', () => {
  const a = createView({ n: 1 });
  a.disc('x', 0, 0, 1);
  a.disc('y', 1, 1, 1);
  const f1 = a.build();
  const b = createView({ n: 2 });
  b.disc('x', 0, 0, 1);
  b.disc('z', 2, 2, 1);
  const f2 = b.build();
  const d = diffFrame(f1, f2);
  assert.deepEqual(d.del, ['y']);
  assert.deepEqual(d.set.map((e) => e.id), ['z']);
  const rebuilt = applyFrame(f1, d);
  assert.deepEqual(rebuilt.entities.map((e) => e.id).sort(), ['x', 'z']);
  assert.equal(applyFrame({ ...f1, n: 9 }, d), null);
});

test('seeded random is repeatable', () => {
  const a = seeded(5);
  const b = seeded(5);
  for (let i = 0; i < 10; i++) assert.equal(a(), b());
});

test('defineGame checks the shape', () => {
  assert.throws(() => defineGame({ meta: { name: 'x' } }), /meta.rules/);
});

test('thin ice finishes with bots at every seat count', () => {
  for (let n = 2; n <= 8; n++) {
    const seats = Array.from({ length: n }, (_, i) => ({ seat: i + 1, name: `Bot ${i + 1}`, bot: true, skill: 0.7 }));
    const run = createRunner(thinIce, { seats, seed: n });
    let placements = null;
    for (let i = 0; i < 150 * 60 && !placements; i++) {
      placements = run.step();
      if (i % 3 === 0) run.frame();
    }
    assert.ok(placements, `no end at ${n} seats`);
    assert.deepEqual(placements.flat().sort((a, b) => a - b), seats.map((s) => s.seat));
  }
});

test('the sample frames the Rust side checks are current', async () => {
  const fs = await import('node:fs');
  const path = new URL('./fixtures/frames.json', import.meta.url);
  const seats = [1, 2, 3, 4].map((seat) => ({ seat, name: `Seat ${seat}`, bot: true, skill: 0.7 }));
  const run = createRunner(thinIce, { seats, seed: 7 });
  const frames = [];
  for (let i = 0; i < 60 * 6; i++) {
    run.step();
    if (i % 60 === 0) frames.push(run.frame());
  }
  const v = createView({ n: 99, t: 1 });
  v.ground('snow');
  v.camera.follow(2, { half: 6, viewer: true });
  v.path('rails', [[0, 0], [2, 3], [4, 3]], { width: 0.9, rails: true, color: 'dark' });
  v.box('wall', 1, 2, 3, 0.5, { color: 'stone', h: 2, yaw: 0.5 });
  v.ball('snowball', 0, 0, 2, { spin: 1.5, seat: 1, color: 'seat' });
  v.marker('goal', 3, 3, 1, { color: 'gold' });
  v.player(2, { x: 1, z: 1, r: 0.6, yaw: 0 }, { pose: 'cheer', eye: 1.45 });
  v.hud({
    objective: 'All of it', alert: 'Now', timer: 12.5, scores: [{ seat: 2, score: 3, label: 'Ice' }], meter: { label: 'Power', value: 0.5 },
    notes: [{ seat: 2, text: 'You hold the gate' }], choices: { id: 4, prompt: 'Which one?', options: ['This', 'That'], answer: 0 },
  });
  v.sound('win');
  v.burst(1, 1, 'gold', 1.2);
  v.shot({ x: 0, y: 1.4, z: 0 }, { x: 0, y: 1, z: 6 }, { seconds: 0.15, drop: 9.8, color: 'pink' });
  frames.push(v.build());
  frames.push(diffFrame(frames[0], frames[1]));
  const json = JSON.stringify(frames, null, 1) + '\n';
  if (process.env.MADE_WRITE_FIXTURE) fs.writeFileSync(path, json);
  assert.equal(fs.readFileSync(path, 'utf8'), json, 'run MADE_WRITE_FIXTURE=1 node --test test/');
});

test('meta may say the goal, how to win and lose, and which inputs it ignores', () => {
  const base = { ...thinIce, meta: { ...thinIce.meta } };
  assert.doesNotThrow(() => defineGame({ ...base, meta: { ...base.meta, unused: ['up', 'down'] } }));
  assert.throws(() => defineGame({ ...base, meta: { ...base.meta, unused: ['jump'] } }), /meta.unused/);
  assert.throws(() => defineGame({ ...base, meta: { ...base.meta, goal: '' } }), /meta.goal/);
  assert.throws(() => defineGame({ ...base, meta: { ...base.meta, win: 'x'.repeat(91) } }), /meta.win/);
});

test('the runner notes when each bot first pressed a button', () => {
  const seats = [1, 2, 3].map((seat) => ({ seat, name: `Seat ${seat}`, bot: seat > 1, skill: 1 }));
  const run = createRunner(thinIce, { seats, seed: 3 });
  for (let i = 0; i < 60 * 15; i++) run.step();
  const { acted } = run.stats();
  assert.equal(acted[1], undefined);
  assert.ok(Object.keys(acted).length >= 1);
});

test('drift turns right clockwise on screen and slides wide', () => {
  const b = body(0, 0, { yaw: Math.PI });
  for (let i = 0; i < 120; i++) drift(b, { x: 0, z: -1 }, 1 / 60);
  assert.ok(b.vz < -5, 'up drives along the heading');
  for (let i = 0; i < 30; i++) drift(b, { x: 1, z: -1 }, 1 / 60);
  assert.ok(b.yaw < Math.PI - 0.5, 'right lowers the yaw');
  const heading = { x: Math.sin(b.yaw), z: Math.cos(b.yaw) };
  const speed = Math.hypot(b.vx, b.vz);
  assert.ok((b.vx * heading.x + b.vz * heading.z) / speed < 0.97, 'the velocity lags the heading');
});

test('first person helpers walk, climb and see along the kit yaw', async () => {
  const { look, walk, fpBody, solid, castRay, rayUpright, canSee, groundAt } = await import('../src/core.js');
  const ahead = look(0, 0);
  assert.ok(Math.abs(ahead.z - 1) < 1e-9, 'yaw 0 looks along +z');
  const b = fpBody(0, 0, { yaw: Math.PI / 2 });
  for (let i = 0; i < 30; i++) walk(b, { x: 0, z: -1 }, 1 / 60);
  assert.ok(b.x > 1 && Math.abs(b.z) < 1e-6, 'up walks the way it faces');
  const r = fpBody(0, 0, { yaw: 0 });
  for (let i = 0; i < 30; i++) walk(r, { x: 1, z: 0 }, 1 / 60);
  assert.ok(r.x < -1, 'right strafes to the right of the view, which is -x when facing +z');
  const step = solid(0, 8, 4, 12, { h: 0.2 });
  const climber = fpBody(0, 0);
  for (let i = 0; i < 60; i++) walk(climber, { x: 0, z: -1 }, 1 / 60, { solids: [step] });
  assert.equal(climber.y, 0.2, 'a low step is walked up');
  const wall = solid(0, 3, 4, 1, { h: 3 });
  const blocked = fpBody(0, 0);
  for (let i = 0; i < 90; i++) walk(blocked, { x: 0, z: -1 }, 1 / 60, { solids: [wall], bounds: { w: 20, d: 20 } });
  assert.ok(blocked.z < 2.5 - 0.4, 'a wall stops it');
  const jumper = fpBody(0, 0);
  walk(jumper, null, 1 / 60, { jump: true });
  assert.ok(jumper.y > 0 && !jumper.ground, 'jump leaves the floor');
  const eye = { x: 0, y: 1.4, z: 0 };
  assert.ok(Math.abs(castRay(eye, ahead, { solids: [wall] }) - 2.5) < 1e-6, 'the ray stops at the wall');
  assert.ok(Math.abs(rayUpright(eye, ahead, { x: 0, y: 0, z: 5, r: 0.5, h: 1.7 }) - 4.5) < 1e-6, 'and finds a player behind it');
  assert.equal(canSee(eye, { x: 0, y: 1, z: 5 }, { solids: [wall] }), false);
  assert.equal(groundAt([step], 0, 8), 0.2);
});

test('a track gives points along its length', async () => {
  const { track } = await import('../src/core.js');
  const t = track([[0, 0], [0, 10], [10, 10]]);
  assert.equal(t.length, 20);
  const mid = t.at(15);
  assert.ok(Math.abs(mid.x - 5) < 1e-9 && Math.abs(mid.z - 10) < 1e-9);
  assert.ok(Math.abs(mid.yaw - Math.PI / 2) < 1e-9);
});

test('the view draws paths, eyes, notes, choices and shots', () => {
  const v = createView();
  v.path('rail', [[0, 0], [1, 2], [3, 3]], { width: 0.9, rails: true, color: 'dark' });
  v.player(1, { x: 0, z: 0 }, { eye: 1.45 });
  v.camera.eyes({ halfX: 20, halfZ: 20 });
  v.hud({ objective: 'x', notes: [{ seat: 1, text: 'You attack' }], choices: { id: 3, prompt: 'Which?', options: ['a', 'b'], answer: 1 } });
  v.shot({ x: 0, y: 1, z: 0 }, { x: 0, y: 1, z: 5 }, { seconds: 0.1, drop: 9.8, color: 'pink' });
  v.burst(0, 0, 'red', 2);
  const f = v.build();
  assert.equal(f.entities[0].kind, 'path');
  assert.equal(f.entities[0].rails, true);
  assert.equal(f.entities[1].h, 1.45);
  assert.equal(f.camera.eyes, true);
  assert.equal(f.hud.choices.answer, 1);
  assert.equal(f.effects[0].kind, 'shot');
  assert.equal(f.effects[1].y, 2);
  assert.throws(() => createView().path('p', [[0, 0]]), /at least 2/);
  assert.throws(() => createView().hud({ choices: { id: 1, prompt: '', options: ['a'] } }), /2 to/);
});

test('the runner hands games look, picks, the new buttons and direction taps', () => {
  const game = defineGame({
    meta: { name: 'Probe', rules: 'r', players: [1, 1], controls: 'first_person', seconds: 10 },
    setup: () => ({ log: [] }),
    tick(state, ctx) {
      const i = ctx.input(1);
      state.log.push({ look: i.look, pick: i.picked(), jump: i.pressed('jump'), up: i.pressed('up') });
    },
    bot: () => ({}),
    view(state, v) {
      v.player(1, { x: 0, z: 0 });
    },
  });
  const run = createRunner(game, { seats: [{ seat: 1, name: 'a' }] });
  run.input(1, { move: { x: 0, z: -1 }, look: { yaw: 7, pitch: 3 }, presses: { jump: 1, pick: 1 }, pick: 2, held: { jump: true } });
  run.step();
  run.step();
  const [first, second] = run.state().log;
  assert.ok(Math.abs(first.look.yaw - (7 - 2 * Math.PI)) < 1e-9, 'the yaw wraps');
  assert.equal(first.look.pitch, 1.45, 'the pitch is clamped');
  assert.equal(first.pick, 2);
  assert.equal(first.jump, true);
  assert.equal(first.up, true, 'pushing up is a tap of up');
  assert.equal(second.pick, null, 'a pick counts once');
  assert.equal(second.up, false);
});

test('an index of solids gives the same answers as the list', async () => {
  const { solidIndex, solid, castRay, walk, fpBody, look, groundAt, seeded } = await import('../src/core.js');
  const rand = seeded(3);
  const solids = Array.from({ length: 80 }, () => solid((rand() - 0.5) * 50, (rand() - 0.5) * 50, 0.5 + rand() * 4, 0.5 + rand() * 4, { y: rand() < 0.2 ? 2 : 0, h: 0.2 + rand() * 3 }));
  const index = solidIndex(solids);
  for (let i = 0; i < 200; i++) {
    const o = { x: (rand() - 0.5) * 50, y: 0.3 + rand() * 3, z: (rand() - 0.5) * 50 };
    const d = look(rand() * 7, (rand() - 0.5) * 0.6);
    assert.ok(Math.abs(castRay(o, d, { solids, range: 60 }) - castRay(o, d, { solids: index, range: 60 })) < 1e-9);
    assert.equal(groundAt(solids, o.x, o.z), groundAt(index, o.x, o.z));
  }
  const a = fpBody(0, 0);
  const b = fpBody(0, 0);
  for (let i = 0; i < 300; i++) {
    const move = { x: Math.sin(i / 20), z: -1 };
    walk(a, move, 1 / 60, { solids });
    walk(b, move, 1 / 60, { solids: index });
  }
  assert.deepEqual(a, b);
});

test('classic shooting games only apply gravity drop to paintball modes', async () => {
  const [
    { default: shooter },
    { default: speedball },
    { default: popgun },
    { default: ricochet },
    { default: retake },
    { default: target },
  ] = await Promise.all([
    import('../classics/shooter.js'),
    import('../classics/speedball.js'),
    import('../classics/popgun.js'),
    import('../classics/ricochet.js'),
    import('../classics/retake.js'),
    import('../classics/target.js'),
  ]);

  const fireLineShot = (game, { from, to, yaw, playerCount = 2 }) => {
    const seats = Array.from({ length: playerCount }, (_, i) => ({ seat: i + 1, name: `P${i + 1}`, bot: false }));
    const run = createRunner(game, { seats, seed: 1 });
    const state = run.state();
    if ('time' in state) state.time = 20;
    if ('fuse' in state) state.fuse = 30;
    Object.assign(state.fighters[0], { x: from[0], y: 0, z: from[1], yaw, pitch: 0, crouch: false });
    if (to) Object.assign(state.fighters[1], { x: to[0], y: 0, z: to[1], yaw: 0, pitch: 0, crouch: false, hp: 150 });
    run.input(1, { move: { x: 0, z: 0 }, look: { yaw, pitch: 0 }, held: { action: true }, presses: { action: 1 } });
    run.step();
    const frame = run.frame();
    const shot = frame.effects.find((e) => e.kind === 'shot');
    assert.ok(shot, `${game.meta.name} should emit a shot effect`);
    return { shot, state };
  };

  // Paint Blasters & Speedball apply 9.8 m/s^2 paintball drop over distance.
  for (const [game, from, to, yaw] of [
    [shooter, [5, -15], [5, 10], 0],
    [speedball, [-10, -15], [10, -15], Math.PI / 2],
  ]) {
    const { shot } = fireLineShot(game, { from, to, yaw });
    assert.equal(shot.drop, 9.8, `${game.meta.name} should emit drop=9.8`);
    assert.ok(shot.y2 < 1.45 - 0.5, `${game.meta.name} shot should drop over distance (got y2=${shot.y2})`);
  }

  // Popgun Knockout, Ricochet Rumble, and Site Retake shoot straight to crosshair with zero drop.
  for (const [game, from, to, yaw, playerCount] of [
    [popgun, [-10, 9], [10, 9], Math.PI / 2, 2],
    [ricochet, [-20, 12], [-2, 12], Math.PI / 2, 2],
    [retake, [-12, 22], [12, 22], Math.PI / 2, 4],
  ]) {
    const { shot, state } = fireLineShot(game, { from, to, yaw, playerCount });
    assert.equal(shot.drop, 0, `${game.meta.name} should emit drop=0`);
    assert.ok(Math.abs(shot.y2 - 1.45) < 1e-3, `${game.meta.name} shot should hit at eye height (got y2=${shot.y2})`);
    assert.ok(
      Math.hypot(shot.x2 - to[0], shot.z2 - to[1]) <= 0.6,
      `${game.meta.name} straight shot should hit rival at (${to[0]}, ${to[1]}), landed at (${shot.x2}, ${shot.z2})`,
    );
    assert.ok(state.fighters[1].hp < 150, `${game.meta.name} rival should take damage`);
  }

  // Target Frenzy shoots straight down the lane at eye height with zero drop.
  {
    const { shot } = fireLineShot(target, { from: [-3.5, 27], to: null, yaw: Math.PI });
    assert.equal(shot.drop, 0, 'Target Frenzy should emit drop=0');
    assert.ok(Math.abs(shot.y2 - 1.45) < 1e-3, `Target Frenzy shot should stay at eye height (got y2=${shot.y2})`);
  }
});
