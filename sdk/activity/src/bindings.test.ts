import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Bindings, MAX_KEYS, bindable, browserStore, keyLabel, keyName, settingsStore, type BindAction, type SavedBindings } from './bindings.ts';
import { controlRows } from './controls.ts';

const ACTIONS: BindAction[] = [
  { id: 'left', name: 'Walk left', does: 'walks left', keys: ['KeyA', 'ArrowLeft'] },
  { id: 'right', name: 'Walk right', does: 'walks right', keys: ['KeyD', 'ArrowRight'] },
  { id: 'jump', name: 'Jump', does: 'jumps', keys: ['Space', 'KeyZ'] },
  { id: 'aimUp', name: 'Aim up', does: 'aims up', keys: ['KeyW', 'ArrowUp'] },
  { id: 'aimDown', name: 'Aim down', does: 'aims down', keys: ['KeyS', 'ArrowDown'] },
  { id: 'pause', name: 'Pause', does: 'pauses', keys: ['KeyP', 'Escape'], required: true },
  { id: 'mute', name: 'Mute', does: 'mutes the sound', keys: ['KeyM'], required: true },
];
const game = () => new Bindings('test', ACTIONS);

function memory(initial: unknown = null) {
  const box = { value: initial as unknown, saves: 0 };
  return {
    box,
    store: {
      load: () => box.value,
      save: (value: SavedBindings | null) => {
        box.value = value;
        box.saves++;
      },
    },
  };
}

test('a game starts on its default keys', () => {
  const b = game();
  assert.deepEqual(b.keys('jump'), ['Space', 'KeyZ']);
  assert.equal(b.action('KeyW'), 'aimUp');
  assert.equal(b.action('KeyQ'), undefined);
  assert.equal(b.isDefault(), true);
  assert.deepEqual(b.keys('pause'), ['Escape', 'KeyP']);
  assert.equal(b.held('jump', new Set(['KeyZ'])), true);
  assert.equal(b.held('jump', new Set(['KeyW'])), false);
});

test('keys read as they are printed, and arrows get words in a sentence', () => {
  assert.equal(keyLabel('KeyW'), 'W');
  assert.equal(keyLabel('Digit4'), '4');
  assert.equal(keyLabel('ShiftLeft'), 'L Shift');
  assert.equal(keyName('ShiftLeft'), 'Left Shift');
  assert.equal(keyLabel('ArrowUp'), '↑');
  assert.equal(keyName('ArrowUp'), 'Up arrow');
  assert.equal(keyName('Space'), 'Space');
  assert.equal(bindable('KeyW'), true);
  assert.equal(bindable('Escape'), false);
  assert.equal(bindable('Tab'), false);
  assert.equal(bindable(''), false);
});

test('a free key is added to an action or put in place of one of its keys', () => {
  const b = game();
  assert.deepEqual(b.bind('jump', 'KeyK'), { ok: true, note: 'K now jumps.' });
  assert.deepEqual(b.keys('jump'), ['Space', 'KeyZ', 'KeyK']);
  assert.deepEqual(b.bind('jump', 'KeyL', 'KeyZ'), { ok: true, note: 'L now jumps.' });
  assert.deepEqual(b.keys('jump'), ['Space', 'KeyL', 'KeyK']);
  assert.equal(b.action('KeyZ'), undefined);
  assert.equal(b.action('KeyL'), 'jump');
  assert.equal(b.isDefault(), false);
});

test('a key another action uses moves over, and the note says what it stopped doing', () => {
  const b = game();
  assert.deepEqual(b.bind('jump', 'KeyW'), { ok: true, note: 'W now jumps. It no longer aims up.' });
  assert.deepEqual(b.keys('jump'), ['Space', 'KeyZ', 'KeyW']);
  assert.deepEqual(b.keys('aimUp'), ['ArrowUp']);
  assert.equal(b.action('KeyW'), 'jump');
  assert.equal(b.action('ArrowUp'), 'aimUp');
});

test('taking the last key of an action says it has none left', () => {
  const b = game();
  b.bind('jump', 'KeyW');
  assert.deepEqual(b.bind('jump', 'ArrowUp', 'KeyZ'), { ok: true, note: 'Up arrow now jumps. It no longer aims up. Aim up has no key now.' });
  assert.deepEqual(b.keys('aimUp'), []);
});

test('a key that already does the action, a full action and keys that cannot be bound are refused', () => {
  const b = game();
  assert.deepEqual(b.bind('jump', 'Space'), { ok: false, note: 'Space already jumps.' });
  assert.deepEqual(b.bind('jump', 'Escape'), { ok: false, note: 'Esc cannot be used here.' });
  assert.deepEqual(b.bind('jump', 'Tab'), { ok: false, note: 'Tab cannot be used here.' });
  b.bind('jump', 'KeyK');
  b.bind('jump', 'KeyL');
  assert.equal(b.keys('jump').length, MAX_KEYS);
  assert.deepEqual(b.bind('jump', 'KeyO'), { ok: false, note: 'Jump already has 4 keys. Change one of them instead.' });
  assert.equal(b.bind('jump', 'KeyO', 'KeyL').ok, true);
  assert.equal(b.bind('nothing', 'KeyO').ok, false);
});

test('removing a key says so, and says when nothing is left', () => {
  const b = game();
  assert.deepEqual(b.remove('jump', 'KeyZ'), { ok: true, note: 'Z no longer jumps.' });
  assert.deepEqual(b.remove('jump', 'Space'), { ok: true, note: 'Space no longer jumps. Jump has no key now.' });
  assert.deepEqual(b.keys('jump'), []);
  assert.equal(b.remove('jump', 'Space').ok, false);
});

test('Pause always keeps a key', () => {
  const b = game();
  assert.deepEqual(b.remove('pause', 'Escape'), { ok: false, note: 'Esc always pauses.' });
  assert.equal(b.locked('pause', 'Escape'), true);
  assert.equal(b.remove('pause', 'KeyP').ok, true);
  assert.deepEqual(b.keys('pause'), ['Escape']);
  assert.deepEqual(b.bind('pause', 'KeyO', 'Escape'), { ok: false, note: 'Esc always pauses.' });
  assert.deepEqual(b.keys('pause'), ['Escape']);
});

test('an action that must keep a key cannot lose its last one, by removing or by moving', () => {
  const b = game();
  assert.deepEqual(b.remove('mute', 'KeyM'), { ok: false, note: 'Mute needs at least one key.' });
  assert.deepEqual(b.bind('jump', 'KeyM'), { ok: false, note: 'M is the only key for Mute. Give Mute another key first.' });
  assert.deepEqual(b.keys('mute'), ['KeyM']);
  assert.equal(b.action('KeyM'), 'mute');
  b.bind('mute', 'KeyN');
  assert.deepEqual(b.bind('jump', 'KeyM'), { ok: true, note: 'M now jumps. It no longer mutes the sound.' });
});

test('reset brings every default back', () => {
  const b = game();
  b.bind('jump', 'KeyW');
  b.remove('left', 'KeyA');
  assert.deepEqual(b.reset(), { ok: true, note: 'Keys are back to the defaults.' });
  assert.equal(b.isDefault(), true);
  assert.deepEqual(b.keys('aimUp'), ['KeyW', 'ArrowUp']);
  assert.equal(b.action('KeyW'), 'aimUp');
});

test('combined rows follow the first key of each action', () => {
  const b = game();
  assert.equal(b.combo(['aimDown', 'jump']), 'S + Space');
  b.bind('jump', 'KeyW', 'Space');
  assert.equal(b.combo(['aimDown', 'jump']), 'S + W');
  b.remove('aimDown', 'KeyS');
  assert.equal(b.combo(['aimDown', 'jump']), '↓ + W');
  b.remove('aimDown', 'ArrowDown');
  assert.equal(b.combo(['aimDown', 'jump']), '');
});

test('the sheet rows read from the bindings', () => {
  const b = game();
  b.bind('jump', 'KeyW');
  const rows = controlRows(
    [
      {
        label: 'Walk',
        bind: [
          { id: 'left', label: 'Left' },
          { id: 'right', label: 'Right' },
        ],
      },
      { label: 'Jump', bind: 'jump', controller: ['A'] },
      {
        label: 'Aim',
        bind: [
          { id: 'aimUp', label: 'Up' },
          { id: 'aimDown', label: 'Down' },
        ],
      },
      { label: 'Drop', combo: ['aimDown', 'jump'] },
      { label: 'Fixed', keyboard: ['Q'] },
    ],
    b,
  );
  assert.deepEqual(
    rows.map((row) => row.keyboard),
    [['A', '←', 'D', '→'], ['Space', 'Z', 'W'], ['↑', 'S', '↓'], ['S + Space'], ['Q']],
  );
});

test('only changed actions are saved, and they come back', () => {
  const { box, store } = memory();
  const b = game();
  b.use(store);
  assert.equal(box.saves, 0);
  b.bind('jump', 'KeyW');
  assert.deepEqual(box.value, { v: 1, keys: { jump: ['Space', 'KeyZ', 'KeyW'], aimUp: ['ArrowUp'] } });
  b.remove('pause', 'KeyP');
  assert.deepEqual((box.value as SavedBindings).keys.pause, []);

  const again = game();
  again.use(store);
  assert.deepEqual(again.keys('jump'), ['Space', 'KeyZ', 'KeyW']);
  assert.deepEqual(again.keys('aimUp'), ['ArrowUp']);
  assert.deepEqual(again.keys('pause'), ['Escape']);
  assert.deepEqual(again.keys('left'), ['KeyA', 'ArrowLeft']);

  again.reset();
  assert.equal(box.value, null);
});

test('listeners hear every change and a load', () => {
  const b = game();
  let heard = 0;
  const stop = b.subscribe(() => heard++);
  b.bind('jump', 'KeyK');
  b.bind('jump', 'KeyK');
  b.use(memory().store);
  assert.equal(heard, 2);
  stop();
  b.reset();
  assert.equal(heard, 2);
});

test('stale or broken saved data falls back cleanly', () => {
  const load = (raw: unknown) => {
    const b = game();
    b.use(memory(raw).store);
    return b;
  };
  for (const junk of [undefined, null, 'x', 7, [], { v: 2, keys: { jump: ['KeyW'] } }, { v: 1 }, { v: 1, keys: [] }, { keys: { jump: ['KeyW'] } }]) {
    assert.equal(load(junk).isDefault(), true, JSON.stringify(junk));
  }

  const b = load({
    v: 1,
    keys: {
      jump: ['KeyW', 7, null, 'Escape', 'Tab', 'not a key', 'KeyW', '<script>'],
      fly: ['KeyF'],
      left: 'KeyQ',
      right: ['KeyD'],
      aimUp: ['KeyW', 'KeyI'],
      mute: [],
      aimDown: ['KeyA', 'KeyB', 'KeyC', 'KeyE', 'KeyG', 'KeyH'],
    },
  });
  assert.deepEqual(b.keys('jump'), ['KeyW']);
  assert.equal(b.find('fly'), undefined);
  assert.equal(b.action('KeyF'), undefined);
  assert.deepEqual(b.keys('right'), ['KeyD']);
  assert.deepEqual(b.keys('aimDown'), ['KeyA', 'KeyB', 'KeyC', 'KeyE']);
  assert.deepEqual(b.keys('left'), ['ArrowLeft']);
  assert.deepEqual(b.keys('aimUp'), ['KeyI']);
  assert.deepEqual(b.keys('mute'), ['KeyM']);
  assert.deepEqual(b.keys('pause'), ['Escape', 'KeyP']);

  const stolen = load({ v: 1, keys: { jump: ['KeyM'], mute: [] } });
  assert.deepEqual(stolen.keys('mute'), ['KeyM']);
  assert.deepEqual(stolen.keys('jump'), []);
});

test('a store that throws leaves the game on its defaults and keeps changes for the visit', () => {
  const b = game();
  b.use({
    load() {
      throw new Error('no storage');
    },
    save() {
      throw new Error('no storage');
    },
  });
  assert.equal(b.isDefault(), true);
  assert.equal(b.bind('jump', 'KeyW').ok, true);
  assert.equal(b.action('KeyW'), 'jump');
});

test('the browser store keeps one entry per game, and shrugs off a browser with no storage', () => {
  const items = new Map<string, string>();
  const storage = {
    getItem: (k: string) => items.get(k) ?? null,
    setItem: (k: string, v: string) => void items.set(k, v),
    removeItem: (k: string) => void items.delete(k),
  };
  const store = browserStore('lampfoot', () => storage);
  assert.equal(store.load(), null);
  store.save({ v: 1, keys: { jump: ['KeyW'] } });
  assert.deepEqual(JSON.parse(items.get('tawks.controls.lampfoot')!), { v: 1, keys: { jump: ['KeyW'] } });
  assert.deepEqual(store.load(), { v: 1, keys: { jump: ['KeyW'] } });
  store.save(null);
  assert.equal(items.size, 0);
  items.set('tawks.controls.lampfoot', '{broken');
  assert.equal(store.load(), null);

  const none = browserStore('lampfoot', () => {
    throw new Error('SecurityError');
  });
  assert.equal(none.load(), null);
  none.save({ v: 1, keys: {} });
});

test('the settings store keeps each game under its own key', () => {
  const settings: Record<string, unknown> = { 'controls.port-run': { v: 1, keys: { run: ['KeyQ'] } } };
  const activity = {
    settings,
    saveSetting: (key: string, value: unknown) => {
      if (value === null) delete settings[key];
      else settings[key] = value;
    },
  };
  const store = settingsStore(activity, 'outroads');
  assert.equal(store.load(), null);
  store.save({ v: 1, keys: { honk: ['KeyJ'] } });
  assert.deepEqual(Object.keys(settings).sort(), ['controls.outroads', 'controls.port-run']);
  assert.deepEqual(settingsStore(activity, 'port-run').load(), { v: 1, keys: { run: ['KeyQ'] } });
  store.save(null);
  assert.deepEqual(Object.keys(settings), ['controls.port-run']);
});
