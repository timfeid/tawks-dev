import { describe, expect, it } from 'vitest';
import { carLine } from './condition';
import type { VehicleView } from './protocol';

const car = (over: Partial<VehicleView> = {}, tyres: VehicleView['damage']['tyres'] = ['ok', 'ok', 'ok', 'ok']): VehicleView => ({
  id: 1, kind: 'stolen', class: 'sedan', colour: 'black', x: 0, z: 0, h: 0,
  damage: { panels: [1, 1, 1, 1], engine: 1, lights: [true, true], tyres, window_broken: false },
  handling: { grip: 1, pull: 0, top_speed: 44, sparks: false, smoke: false },
  driver: 'a', riders: [], owner: null, siren: false, spotlight: false, ...over,
});

describe('the car line', () => {
  it('counts a spiked car down to its rims and to the end', () => {
    expect(carLine(car({ limp: { rims_in: 11.2, finished_in: 56.2 } }, ['flat', 'flat', 'flat', 'flat']), 'mph')).toEqual({ text: 'Car 100%, every tyre flat, rims in 12 s, finished in 57 s of driving', urgent: true });
    expect(carLine(car({ limp: { rims_in: 30, finished_in: 30 } }, ['rim', 'rim', 'flat', 'flat']), 'mph').text).toBe('Car 100%, on the front rims, finished in 30 s of driving');
    expect(carLine(car({ limp: { rims_in: 9, finished_in: null } }, ['flat', 'flat', 'ok', 'ok']), 'mph')).toEqual({ text: 'Car 100%, flat tyres, on the rims in 9 s of driving', urgent: false });
    expect(carLine(car({}, ['rim', 'rim', 'ok', 'ok']), 'mph').text).toBe('Car 100%, on the rims, it will limp home');
  });

  it('says how fast a smoking engine still goes, and when a car is done', () => {
    expect(carLine(car({ handling: { grip: 1, pull: 0, top_speed: 21.6, sparks: false, smoke: true } }), 'mph').text).toBe('Car 100%, engine smoking, tops out at 48 mph');
    expect(carLine(car({ handling: { grip: 1, pull: 0, top_speed: 0, sparks: false, smoke: true } }), 'kmh')).toEqual({ text: 'Car 100%, will not drive', urgent: true });
  });

  it('reads a car from a server that sends no countdown', () => {
    expect(carLine(car({}, ['flat', 'flat', 'ok', 'ok']), 'mph').text).toBe('Car 100%, flat tyres');
  });
});
