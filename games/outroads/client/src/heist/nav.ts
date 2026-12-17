/**
 * The suggested route to the current target, GPS style. The server finds the
 * way along the road graph; this asks again when the target moves or the
 * player strays from the line, and trims the part already driven.
 */

import type { Target } from './objective';

export type Pt = [number, number];

const MOVED = 30;
const STRAYED = 45;
const ARRIVED = 25;
const ASK_EVERY = 3;
const REFRESH = 20;
/** A route that runs out of loaded roads is asked for again sooner, as the tiles between arrive. */
const REFRESH_PARTIAL = 6;

export function closestOnLine(line: Pt[], x: number, z: number): { i: number; t: number; d: number; px: number; pz: number } {
  let best = { i: 0, t: 0, d: Infinity, px: line[0]?.[0] ?? x, pz: line[0]?.[1] ?? z };
  for (let i = 0; i + 1 < line.length; i++) {
    const [ax, az] = line[i];
    const [bx, bz] = line[i + 1];
    const dx = bx - ax;
    const dz = bz - az;
    const len2 = dx * dx + dz * dz;
    const t = len2 > 0 ? Math.max(0, Math.min(1, ((x - ax) * dx + (z - az) * dz) / len2)) : 0;
    const px = ax + dx * t;
    const pz = az + dz * t;
    const d = Math.hypot(x - px, z - pz);
    if (d < best.d) best = { i, t, d, px, pz };
  }
  return best;
}

export class Nav {
  waypoint: Target | null = null;
  enabled = true;
  private line: Pt[] | null = null;
  private complete = true;
  private goal: Target | null = null;
  private askedFor: Pt | null = null;
  private askedAt = -Infinity;

  constructor(private ask: (from: Pt, to: Pt) => void) {}

  /** Where the route leads: the player's own waypoint, else the objective's spot. */
  get target(): Target | null {
    return this.waypoint ?? this.goal;
  }

  setWaypoint(x: number, z: number) {
    this.waypoint = { x, z, r: 0, label: 'Waypoint', kind: 'waypoint' };
  }

  clearWaypoint() {
    this.waypoint = null;
  }

  update(now: number, x: number, z: number, goal: Target | null) {
    this.goal = goal;
    if (this.waypoint && Math.hypot(this.waypoint.x - x, this.waypoint.z - z) < ARRIVED) this.waypoint = null;
    const t = this.target;
    if (!t || !this.enabled) {
      this.line = null;
      this.askedFor = null;
      return;
    }
    const moved = !this.askedFor || Math.hypot(this.askedFor[0] - t.x, this.askedFor[1] - t.z) > MOVED;
    if (moved && this.line && this.askedFor) this.line = null;
    const strayed = !!this.line && closestOnLine(this.line, x, z).d > STRAYED;
    const stale = now - this.askedAt > (this.complete ? REFRESH : REFRESH_PARTIAL);
    const due = (moved && now - this.askedAt > 0.5) || ((strayed || stale) && now - this.askedAt > ASK_EVERY);
    if (due) {
      this.askedAt = now;
      this.askedFor = [t.x, t.z];
      this.ask([x, z], [t.x, t.z]);
    }
  }

  /** A reply from the server, kept only while it still answers the current target. */
  receive(target: Pt, points: Pt[] | null, complete = true) {
    if (!this.askedFor || Math.hypot(target[0] - this.askedFor[0], target[1] - this.askedFor[1]) > 1) return;
    this.line = points && points.length >= 2 ? points : null;
    this.complete = complete;
  }

  /** The route still ahead of a point, starting where the player is on it, and its length. */
  ahead(x: number, z: number): { line: Pt[]; length: number; complete: boolean } | null {
    const line = this.line;
    if (!line) return null;
    const c = closestOnLine(line, x, z);
    const out: Pt[] = [[c.px, c.pz], ...line.slice(c.i + 1)];
    let length = 0;
    for (let i = 0; i + 1 < out.length; i++) length += Math.hypot(out[i + 1][0] - out[i][0], out[i + 1][1] - out[i][1]);
    return { line: out, length, complete: this.complete };
  }
}
