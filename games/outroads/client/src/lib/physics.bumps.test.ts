import { describe, expect, it } from 'vitest';
import { forwardSpeed, newCar, step, type Controls, type Env } from './physics';
import { heightAt, type Heights } from './terrain';
import type { RoadHit } from './roads';

/** Rolling ground on the terrain grid's 29 m cells with a meter of DEM noise, a bridge deck whose ends sit off the ground, and a seam step. */
function hillyStreet(): Env {
  const n = 65;
  const size = 1850;
  const h = new Float32Array(n * n);
  let seed = 7;
  const noise = () => ((seed = (seed * 16807) % 2147483647) / 2147483647 - 0.5) * 1.2;
  for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) h[j * n + i] = 6 * Math.sin(j / 5) + noise();
  const grid: Heights = { n, h, bounds: [-size / 2, -size, size] };
  const terrain = (x: number, z: number) => heightAt(grid, x, z) + (z < -1200 ? 0.2 : 0);
  const deck = (z: number) => (z < -400 && z > -460 ? terrain(0, -400) + 0.5 + ((-400 - z) / 60) * (terrain(0, -460) - terrain(0, -400) - 0.3) : NaN);
  return {
    road: (x, z): RoadHit => ({ dist: Math.abs(x), px: 0, pz: z, dx: 0, dz: -1, half: 6 }),
    walls: () => {},
    ground: (x, z, y) => {
      const t = terrain(x, z);
      const d = deck(z);
      return !Number.isNaN(d) && d > t && y >= d - 2 ? d : t;
    },
    cars: [],
    assist: false,
  };
}

function run(target: number, frame: () => number) {
  const e = hillyStreet();
  const car = newCar(0, -10, 0, e.ground(0, -10, Infinity));
  car.vz = -target;
  let maxAbove = 0;
  let air = 0;
  while (car.z > -1750) {
    const speed = forwardSpeed(car);
    const controls: Controls = { throttle: speed < target ? 1 : 0, brake: speed > target + 2 ? 0.3 : 0, steer: 0, handbrake: false };
    const dt = frame();
    step(car, controls, dt, e);
    maxAbove = Math.max(maxAbove, car.y - e.ground(car.x, car.z, car.y + 1));
    if (car.airborne) air += dt;
  }
  return { maxAbove, air };
}

describe('bumpy streets', () => {
  for (const target of [10, 20, 30, 44]) {
    it(`hugs the road at ${target} m/s`, () => {
      let seed = 3;
      const jitter = () => 1 / 60 + (((seed = (seed * 16807) % 2147483647) / 2147483647) - 0.5) * 0.006;
      const steady = run(target, () => 1 / 60);
      const jittery = run(target, jitter);
      console.log(`${target} m/s: steady max ${steady.maxAbove.toFixed(2)} m air ${steady.air.toFixed(2)} s, jittery max ${jittery.maxAbove.toFixed(2)} m air ${jittery.air.toFixed(2)} s`);
      for (const r of [steady, jittery]) {
        expect(r.maxAbove).toBeLessThan(0.6);
        expect(r.air).toBeLessThan(0.6);
      }
    });
  }
});
