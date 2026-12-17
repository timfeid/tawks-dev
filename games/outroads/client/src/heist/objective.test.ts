import { describe, expect, it } from 'vitest';
import { objective, type Where } from './objective';
import type { HeistView, VehicleView } from './protocol';

const damage = { panels: [1, 1, 1, 1], engine: 1, lights: [true, true], tyres: ['ok', 'ok', 'ok', 'ok'], window_broken: false } as VehicleView['damage'];
const handling = { grip: 1, pull: 0, top_speed: 44, sparks: false, smoke: false };

function vehicle(id: number, kind: VehicleView['kind'], x: number, z: number, over: Partial<VehicleView> = {}): VehicleView {
  return { id, kind, class: 'sedan', colour: 'black', x, z, h: 0, damage, handling, driver: null, riders: [], owner: null, siren: false, spotlight: false, ...over };
}

function view(role: 'thief' | 'cop', over: Partial<HeistView> = {}): HeistView {
  return {
    phase: { phase: 'running', left: 600 },
    settings: { max_thieves: 4, max_cops: 6, difficulty: 'normal', minutes: 15, route: true },
    me: { role, place: { at: 'foot' }, arrested: false },
    players: [{ id: 'ash', name: 'ash', role, place: { at: 'foot' }, arrested: false, online: true }],
    vehicles: [],
    pings: [],
    pursuit: 'calm',
    spikes: [],
    world: 1,
    gate: { x: 0, z: 0, r: 22 },
    search: null,
    dev: false,
    contract: { class: 'suv', shade: 'dark', text: 'dark SUV, Bayonne or Union', towns: [{ name: 'Bayonne', county: 'Hudson', x: 3000, z: 1000, r: 900 }, { name: 'Union', county: 'Union', x: -8000, z: 2000, r: 900 }] },
    ...over,
  };
}

const at = (x: number, z: number, over: Partial<Where> = {}): Where => ({ me: 'ash', x, z, onFoot: false, matchHere: false, ...over });

describe('objectives', () => {
  it('sends the crew to the nearer contract town as an area, not a car', () => {
    const v = view('thief', { vehicles: [vehicle(1, 'crew', 0, 0, { driver: 'ash' })] });
    const o = objective(v, null, at(0, 0))!;
    expect(o.text).toBe('Drive to Bayonne or Union and find a dark SUV');
    expect(o.target).toMatchObject({ kind: 'area', label: 'Bayonne', r: 900 });
  });

  it('asks for a walk once inside the area, and names the match up close', () => {
    const v = view('thief', { vehicles: [vehicle(1, 'crew', 3000, 1000)] });
    expect(objective(v, null, at(3100, 1000, { onFoot: true }))!.text).toBe('Walk the street and check parked cars for a dark SUV');
    expect(objective(v, null, at(3100, 1000, { onFoot: true, matchHere: true }))!.text).toBe('That is the one. Press E to try it');
    expect(objective(v, null, at(3100, 1000, { onFoot: true }))!.target).toBeNull();
  });

  it('points the stolen car at the gate and says when to lose the police', () => {
    const stolen = vehicle(2, 'stolen', 2500, 900, { driver: 'ash' });
    expect(objective(view('thief', { vehicles: [stolen] }), null, at(2500, 900))).toMatchObject({ text: 'Bring it to the port gate', target: { kind: 'gate' } });
    expect(objective(view('thief', { vehicles: [stolen], pursuit: 'pursuit' }), null, at(2500, 900))!.text).toBe('Lose the police');
    const walking = view('thief', { vehicles: [{ ...stolen, driver: null }] });
    expect(objective(walking, null, at(2400, 900, { onFoot: true }))!.target).toMatchObject({ kind: 'car', x: 2500 });
  });

  it('writes off a car that will not drive and sends the crew for another', () => {
    const dead = vehicle(2, 'stolen', 2500, 900, { driver: 'ash', handling: { ...handling, top_speed: 0 } });
    expect(objective(view('thief', { vehicles: [dead] }), null, at(2500, 900))).toEqual({ text: 'This car is finished. Get out and take another dark SUV', target: null });
    const left = view('thief', { vehicles: [{ ...dead, driver: null }] });
    expect(objective(left, null, at(3100, 1000, { onFoot: true }))!.text).toBe('Walk the street and check parked cars for a dark SUV');
    const second = vehicle(3, 'stolen', 3200, 1000);
    expect(objective(view('thief', { vehicles: [{ ...dead, driver: null }, second] }), null, at(3100, 1000, { onFoot: true }))!.target).toMatchObject({ kind: 'car', x: 3200 });
  });

  it('gives cops the newest call, then the search area, then a patrol', () => {
    const pings = [
      { id: 1, kind: 'witness' as const, x: 10, z: 20, text: 'Someone trying car doors', age: 40, by: null },
      { id: 2, kind: 'reader' as const, x: 500, z: 20, text: 'Plate reader hit on US 1', age: 5, by: null },
    ];
    expect(objective(view('cop', { pings }), null, at(0, 0))).toMatchObject({ text: 'Respond: Plate reader hit on US 1', target: { kind: 'call', x: 500 } });
    const searching = view('cop', { pursuit: 'search', search: { x: 7, z: 8, r: 260 } });
    expect(objective(searching, null, at(0, 0))!.target).toMatchObject({ kind: 'search', r: 260 });
    expect(objective(view('cop'), null, at(0, 0))).toEqual({ text: 'Patrol. Dispatch calls in break-ins and plate hits', target: null });
  });

  it('gives an idle cop the nearest town to patrol', () => {
    const world = { version: 1, parked: [], readers: [], towns: [{ name: 'Kearny', x: 4000, z: 0, r: 900 }, { name: 'Union', x: -9000, z: 0, r: 900 }] };
    expect(objective(view('cop'), world, at(0, 0))).toEqual({ text: 'Patrol Kearny until a call comes in', target: { x: 4000, z: 0, r: 900, label: 'Kearny', kind: 'area' } });
    expect(objective(view('cop'), world, at(3800, 100))).toEqual({ text: 'Cruise the side streets of Kearny and watch for people at parked cars', target: null });
  });

  it('sends an idle cop to the nearest town dispatch named', () => {
    const tip = [{ name: 'Union', x: -9000, z: 0, r: 900 }, { name: 'Hillside', x: -6000, z: 0, r: 700 }];
    const world = { version: 1, parked: [], readers: [], towns: [{ name: 'Kearny', x: 400, z: 0, r: 900 }] };
    expect(objective(view('cop', { tip }), world, at(0, 0))).toMatchObject({ text: 'Tip: a crew is after a car in Union or Hillside. Get to Hillside', target: { label: 'Hillside', kind: 'area' } });
    expect(objective(view('cop', { tip }), world, at(-6100, 0))!.text).toBe('Cruise the side streets of Hillside and watch for people at parked cars. The tip also named Union');
  });

  it('sends a cop with a description and no call to the roads into the port', () => {
    expect(objective(view('cop', { wanted: 'dark sedan' }), null, at(5000, 0))).toMatchObject({ text: 'Cut it off. The dark sedan has to come back to the port', target: { label: 'Port roads', r: 900 } });
    expect(objective(view('cop', { wanted: 'dark sedan' }), null, at(300, 0))).toEqual({ text: 'Watch the roads into the port for the dark sedan', target: null });
    const far = [{ id: 1, kind: 'witness' as const, x: 9000, z: 0, text: 'Reckless driver reported, heading east', age: 3, by: null }];
    expect(objective(view('cop', { wanted: 'dark sedan', pings: far }), null, at(2000, 0))!.text).toBe('Cut it off. The dark sedan has to come back to the port');
    const near = [{ ...far[0], x: 3500 }];
    expect(objective(view('cop', { wanted: 'dark sedan', pings: near }), null, at(2000, 0))!.text).toBe('Respond: Reckless driver reported, heading east');
  });

  it('counts down a spiked car and says what is left to do', () => {
    const spiked = vehicle(2, 'stolen', 2500, 900, { driver: 'ash', limp: { rims_in: 3, finished_in: 41.3 } });
    expect(objective(view('thief', { vehicles: [spiked] }), null, at(2500, 900))).toMatchObject({ text: 'The tyres give out in 42 s of driving. Make the gate, or leave it and take another dark SUV', target: { kind: 'gate' } });
  });

  it('says nothing outside a running run', () => {
    expect(objective(view('thief', { phase: { phase: 'setup' } }), null, at(0, 0))).toBeNull();
  });
});
