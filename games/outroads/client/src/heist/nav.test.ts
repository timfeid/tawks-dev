import { describe, expect, it } from 'vitest';
import { Nav, type Pt } from './nav';

describe('route following', () => {
  it('asks for the way to a waypoint, follows the reply and drops the waypoint on arrival', () => {
    const asks: [Pt, Pt][] = [];
    const nav = new Nav((from, to) => asks.push([from, to]));
    nav.setWaypoint(400, 0);
    nav.update(0, 0, 0, null);
    expect(asks).toEqual([[[0, 0], [400, 0]]]);
    nav.receive([400, 0], [[0, 0], [0, 200], [400, 200], [400, 0]]);
    const ahead = nav.ahead(0, 100)!;
    expect(ahead.line[0]).toEqual([0, 100]);
    expect(ahead.length).toBeCloseTo(100 + 400 + 200);
    nav.update(1, 390, 5, null);
    expect(nav.waypoint).toBeNull();
  });

  it('asks again when the player strays from the line, not on every frame', () => {
    const asks: [Pt, Pt][] = [];
    const nav = new Nav((from, to) => asks.push([from, to]));
    const goal = { x: 1000, z: 0, r: 0, label: 'Port gate', kind: 'gate' as const };
    nav.update(0, 0, 0, goal);
    nav.receive([1000, 0], [[0, 0], [1000, 0]]);
    for (let t = 0.1; t < 2; t += 0.1) nav.update(t, t * 10, 2, goal);
    expect(asks.length).toBe(1);
    nav.update(4, 300, 120, goal);
    expect(asks.length).toBe(2);
    expect(asks[1][0]).toEqual([300, 120]);
  });

  it('ignores a late reply for an old target and has no line with routes off', () => {
    const nav = new Nav(() => {});
    nav.setWaypoint(50, 50);
    nav.update(0, 0, 0, null);
    nav.receive([999, 999], [[0, 0], [999, 999]]);
    expect(nav.ahead(0, 0)).toBeNull();
    nav.receive([50, 50], [[0, 0], [50, 50]]);
    expect(nav.ahead(0, 0)).not.toBeNull();
    nav.enabled = false;
    nav.update(1, 0, 0, null);
    expect(nav.ahead(0, 0)).toBeNull();
  });
});
