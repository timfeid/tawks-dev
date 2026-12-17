import { test } from 'node:test';
import assert from 'node:assert/strict';
import { resolveDay } from './day.ts';

const evening = new Date(2026, 10, 12, 23, 30);

test('a written day is kept, padded', () => {
  assert.equal(resolveDay('2026-11-03'), '2026-11-03');
  assert.equal(resolveDay(' 2026-3-7 '), '2026-03-07');
  assert.equal(resolveDay('2024-02-29'), '2024-02-29');
});

test('days that do not exist are no day', () => {
  for (const bad of ['2026-02-30', '2026-13-01', '2026-00-10', '26-01-01', '2026/01/01', '2026-01-01T00:00:00Z', 'tomorrow', '', null, 20261103]) {
    assert.equal(resolveDay(bad, evening), null, String(bad));
  }
});

test('today counts from the viewer own day, late in the evening too', () => {
  assert.equal(resolveDay('today', evening), '2026-11-12');
  assert.equal(resolveDay('Today + 7', evening), '2026-11-19');
  assert.equal(resolveDay('today-30', evening), '2026-10-13');
  assert.equal(resolveDay('today+50', evening), '2027-01-01');
  assert.equal(resolveDay('today+99999', evening), null);
  assert.equal(resolveDay('today*2', evening), null);
});
