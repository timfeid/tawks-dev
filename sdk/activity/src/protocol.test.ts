import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MAX_SETTINGS, MAX_SETTING_BYTES, PRESENCE_TEXT_MAX, SOUND_ON, readPresence, readSettings, readSound, soundLevel, withSetting, type HostMessage } from './protocol.ts';
import { hostOutput } from './audio.ts';

test('saved settings are read back with anything malformed dropped', () => {
  assert.deepEqual(readSettings(null), {});
  assert.deepEqual(readSettings(['a']), {});
  assert.deepEqual(readSettings({ 'controls.lampfoot': { v: 1 }, 'bad key': 1, gone: null }), { 'controls.lampfoot': { v: 1 } });
  const many = Object.fromEntries(Array.from({ length: 40 }, (_, i) => [`k${i}`, i]));
  assert.equal(Object.keys(readSettings(many)).length, MAX_SETTINGS);
});

test('a game may set and forget small settings, within its limits', () => {
  const one = withSetting({}, 'controls.lampfoot', { v: 1, keys: { jump: ['KeyW'] } });
  assert.deepEqual(one, { 'controls.lampfoot': { v: 1, keys: { jump: ['KeyW'] } } });
  assert.deepEqual(withSetting(one!, 'controls.lampfoot', null), {});
  assert.equal(withSetting({}, 'bad key', 1), undefined);
  assert.equal(withSetting({}, 5, 1), undefined);
  assert.equal(withSetting({}, 'big', 'x'.repeat(MAX_SETTING_BYTES)), undefined);
  const full = Object.fromEntries(Array.from({ length: MAX_SETTINGS }, (_, i) => [`k${i}`, i]));
  assert.equal(withSetting(full, 'one-more', 1), undefined);
  assert.deepEqual(withSetting(full, 'k3', 'new')?.k3, 'new');
  const loop: Record<string, unknown> = {};
  loop.self = loop;
  assert.equal(withSetting({}, 'loop', loop), undefined);
});

test('a game presence is trimmed, capped and checked', () => {
  assert.deepEqual(readPresence({ details: '  Bully by Shinedown ', state: 'Drums, Expert', started_at: 1793875345000.4 }), {
    details: 'Bully by Shinedown',
    state: 'Drums, Expert',
    started_at: 1793875345000,
  });
  assert.deepEqual(readPresence({ details: 'Picking a song' }), { details: 'Picking a song', state: null, started_at: null });
  assert.equal(readPresence({ details: 'x'.repeat(500) })?.details?.length, PRESENCE_TEXT_MAX);
  assert.equal(readPresence(null), null);
  assert.equal(readPresence({ details: ' ', state: '' }), null);
  assert.equal(readPresence({ details: 5 }), undefined);
  assert.equal(readPresence({ details: 'a', started_at: 'soon' }), undefined);
  assert.equal(readPresence({ details: 'a', started_at: -1 }), undefined);
  assert.deepEqual(readPresence({ details: 'Lampfoot with Mara', party: { size: 2, max: 16 } })?.party, { size: 2, max: 16 });
  assert.equal(readPresence({ details: 'a', party: null })?.party, undefined);
  for (const party of [{ size: 3, max: 2 }, { size: 0, max: 4 }, { size: 1, max: 65 }, { size: 1.5, max: 4 }, { size: '2', max: 4 }, 'two']) {
    assert.equal(readPresence({ details: 'a', party }), undefined);
  }
  assert.equal(readPresence(['a']), undefined);
  assert.equal(readPresence('a'), undefined);
});

test('a sound state is read with anything missing or wrong taken as loud and on screen', () => {
  assert.deepEqual(readSound({ volume: 0.4, muted: true, hidden: false }), { volume: 0.4, muted: true, hidden: false });
  assert.deepEqual(readSound(undefined), SOUND_ON);
  assert.deepEqual(readSound({}), SOUND_ON);
  assert.deepEqual(readSound({ volume: 'loud', muted: 'yes', hidden: 1 }), SOUND_ON);
  assert.equal(readSound({ volume: 7 }).volume, 1);
  assert.equal(readSound({ volume: -1 }).volume, 0);
  assert.equal(readSound({ volume: NaN }).volume, 1);
});

test('the level a game plays at is the volume, or nothing while muted or off screen', () => {
  assert.equal(soundLevel({ volume: 0.6, muted: false, hidden: false }), 0.6);
  assert.equal(soundLevel({ volume: 0.6, muted: true, hidden: false }), 0);
  assert.equal(soundLevel({ volume: 0.6, muted: false, hidden: true }), 0);
  assert.equal(soundLevel({ volume: 0, muted: false, hidden: false }), 0);
});

test('the sound message and an init with or without sound are host messages', () => {
  const messages: HostMessage[] = [
    { type: 'sound', sound: { volume: 1, muted: true, hidden: false } },
    { type: 'init', me: { id: 'u' }, lobby: null, state: null, sound: SOUND_ON },
    { type: 'init', me: { id: 'u' }, lobby: null, state: null },
  ];
  assert.equal(messages.length, 3);
});

test('the host output gain follows the host and tells the game each new level', () => {
  let listener = (_: typeof SOUND_ON) => {};
  const host = { sound: { volume: 0.5, muted: false, hidden: false }, onSound: (next: typeof listener) => ((listener = next), () => {}) };
  const set: number[] = [];
  const gain = { value: 1, setTargetAtTime: (value: number) => set.push(value) };
  const node = { gain, connect: (to: unknown) => assert.equal(to, 'speakers') };
  const output = hostOutput(host, { currentTime: 0, destination: 'speakers', createGain: () => node });
  assert.equal(gain.value, 0.5);
  const levels: number[] = [];
  output.onLevel((level) => levels.push(level));
  listener({ volume: 0.5, muted: true, hidden: false });
  listener({ volume: 0.5, muted: true, hidden: true });
  listener({ volume: 0.8, muted: false, hidden: false });
  assert.deepEqual(set, [0, 0.8]);
  assert.deepEqual(levels, [0, 0.8]);
  assert.equal(output.level, 0.8);
});
