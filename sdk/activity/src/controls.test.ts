import { test } from 'node:test';
import assert from 'node:assert/strict';
import { controlRows } from './controls.ts';

test('control rows keep the order and drop empty bindings', () => {
  const rows = controlRows([
    { label: 'Jump', keyboard: ['Space', ''], controller: ['A'], touch: ' Jump button ' },
    { label: 'Pause', keyboard: ['Esc'] },
  ]);
  assert.deepEqual(rows, [
    { label: 'Jump', keyboard: ['Space'], controller: ['A'], touch: 'Jump button' },
    { label: 'Pause', keyboard: ['Esc'], controller: [], touch: '' },
  ]);
});
