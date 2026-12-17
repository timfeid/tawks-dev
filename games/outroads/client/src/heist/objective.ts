/**
 * The one thing a player should do next, worded for the top of the screen,
 * and the spot it points at. Thieves get an area for the contract, never the
 * car itself, so finding it on foot stays the game.
 */

import { CLASS_LABEL, type HeistView, type HeistWorld, type Ping, type VehicleView } from './protocol';

export type TargetKind = 'area' | 'gate' | 'car' | 'call' | 'search' | 'waypoint';
export type Target = { x: number; z: number; r: number; label: string; kind: TargetKind };
export type Objective = { text: string; target: Target | null };

export type Where = { me: string | null; x: number; z: number; onFoot: boolean; matchHere: boolean };

const CALLS = new Set<Ping['kind']>(['report', 'seen', 'flagged', 'reader', 'witness', 'alarm']);
const CALL_RADIUS = 120;
const BACK_TO_CAR = 30;
const PORT_APPROACH = 900;
const CHASE_FROM_BEHIND = 3000;

function seatOf(view: HeistView, me: string | null): VehicleView | undefined {
  if (!me) return undefined;
  return view.vehicles.find((v) => v.driver === me || v.riders.includes(me));
}

const occupied = (v: VehicleView) => !!v.driver || v.riders.length > 0;
const finished = (v: VehicleView) => v.handling.top_speed <= 0;

/** The stolen car worth going for: the one this player is in, else one with the crew in it, else one that still drives. */
export function stolenCar(view: HeistView, me: string | null): VehicleView | undefined {
  const stolen = view.vehicles.filter((v) => v.kind === 'stolen');
  return stolen.find((v) => v.id === seatOf(view, me)?.id) ?? stolen.find(occupied) ?? stolen.find((v) => !finished(v));
}

const far = (v: { x: number; z: number }, w: Where, d: number) => Math.hypot(v.x - w.x, v.z - w.z) > d;

export function objective(view: HeistView, world: HeistWorld | null, w: Where): Objective | null {
  if (view.phase.phase !== 'running' || !view.me?.role) return null;
  if (view.me.arrested) return { text: 'You were arrested. Watch the rest of the run', target: null };
  return view.me.role === 'thief' ? thief(view, world, w) : cop(view, world, w);
}

function thief(view: HeistView, world: HeistWorld | null, w: Where): Objective {
  const gate: Target = { x: view.gate.x, z: view.gate.z, r: view.gate.r, label: 'Port gate', kind: 'gate' };
  const seat = seatOf(view, w.me);
  const take = view.take;
  if (take?.mine) {
    const step = take.stage.stage === 'door' ? 'Pick a way in' : take.stage.stage === 'lock' ? 'Work the lock' : take.stage.stage === 'ignition' ? 'Start the engine' : 'Get in';
    return { text: step, target: null };
  }
  const c = view.contract;
  const want = c ? `${c.shade} ${CLASS_LABEL[c.class]}` : 'car';
  const stolen = stolenCar(view, w.me);
  if (stolen) {
    if (seat?.id === stolen.id) {
      if (finished(stolen)) return { text: `This car is finished. Get out and take another ${want}`, target: null };
      const left = stolen.limp?.finished_in ?? null;
      if (left !== null) return { text: `The tyres give out in ${Math.max(1, Math.ceil(left))} s of driving. Make the gate, or leave it and take another ${want}`, target: gate };
      if (view.pursuit === 'pursuit') return { text: 'Lose the police', target: gate };
      if (view.pursuit === 'search') return { text: 'Stay out of sight while they search', target: gate };
      return { text: 'Bring it to the port gate', target: gate };
    }
    if (seat) return { text: 'Follow the stolen car to the port gate', target: gate };
    return { text: 'Get in the stolen car', target: { x: stolen.x, z: stolen.z, r: 0, label: 'Stolen car', kind: 'car' } };
  }
  if (take) {
    const car = world?.parked.find((p) => p.id === take.car);
    const name = view.players.find((p) => p.id === take.thief)?.name ?? 'your crew';
    return { text: `Keep a lookout while ${name} works the car`, target: car ? { x: car.x, z: car.z, r: 0, label: 'The car', kind: 'car' } : null };
  }
  if (!c) return { text: 'Wait for the buyer', target: null };
  const towns = [...c.towns].sort((a, b) => Math.hypot(a.x - w.x, a.z - w.z) - a.r - (Math.hypot(b.x - w.x, b.z - w.z) - b.r));
  const near = towns[0];
  const inside = !!near && !far(near, w, near.r);
  if (inside) {
    if (!w.onFoot) return { text: `Park and walk the street. Look for a ${want}`, target: null };
    if (w.matchHere) return { text: 'That is the one. Press E to try it', target: null };
    return { text: `Walk the street and check parked cars for a ${want}`, target: null };
  }
  const crew = view.vehicles.find((v) => v.kind === 'crew');
  if (w.onFoot && crew && far(crew, w, BACK_TO_CAR)) {
    return { text: 'Get back in the crew car', target: { x: crew.x, z: crew.z, r: 0, label: 'Crew car', kind: 'car' } };
  }
  const names = c.towns.map((t) => t.name).join(' or ');
  return { text: `Drive to ${names} and find a ${want}`, target: near ? { x: near.x, z: near.z, r: near.r, label: near.name, kind: 'area' } : null };
}

function cop(view: HeistView, world: HeistWorld | null, w: Where): Objective {
  const wanted = view.wanted ?? 'stolen car';
  const search = view.search;
  if (view.pursuit === 'pursuit') {
    return { text: `Stop the ${wanted}: box it in or lay spikes`, target: search ? { ...search, r: 0, label: 'Last seen', kind: 'search' } : null };
  }
  if (view.pursuit === 'search' && search) {
    return { text: 'Search where it was last seen', target: { ...search, label: 'Search area', kind: 'search' } };
  }
  const cruiser = view.vehicles.find((v) => v.kind === 'cruiser' && v.owner === w.me);
  if (w.onFoot && cruiser && far(cruiser, w, BACK_TO_CAR)) {
    return { text: 'Get back in your cruiser', target: { x: cruiser.x, z: cruiser.z, r: 0, label: 'Cruiser', kind: 'car' } };
  }
  const call = view.pings.filter((p) => CALLS.has(p.kind)).sort((a, b) => a.age - b.age)[0];
  // A reported car is coming back to the port. A call farther off than the port roads is a chase from behind; cutting it off is the better play.
  const portCloser = !!view.wanted && !!call && Math.hypot(call.x - w.x, call.z - w.z) > Math.max(CHASE_FROM_BEHIND, Math.hypot(view.gate.x - w.x, view.gate.z - w.z));
  if (call && !portCloser) return { text: `Respond: ${call.text}`, target: { x: call.x, z: call.z, r: CALL_RADIUS, label: call.text, kind: 'call' } };
  // With no call to answer, the nearest town is somewhere to be: crews work the side streets, and a cop who is close sees them.
  const named = (list: string[]) => (list.length > 1 ? `${list.slice(0, -1).join(', ')} or ${list[list.length - 1]}` : (list[0] ?? ''));
  const town = [...(view.tip?.length ? view.tip : (world?.towns ?? []))].sort((a, b) => Math.hypot(a.x - w.x, a.z - w.z) - a.r - (Math.hypot(b.x - w.x, b.z - w.z) - b.r))[0];
  const beat: Target | null = town && far(town, w, town.r) ? { x: town.x, z: town.z, r: town.r, label: town.name, kind: 'area' } : null;
  if (view.wanted) {
    // A reported car has one place to go, so with no fresher call the roads into the port are where to be.
    const gate = { x: view.gate.x, z: view.gate.z };
    if (far(gate, w, PORT_APPROACH)) return { text: `Cut it off. The ${wanted} has to come back to the port`, target: { ...gate, r: PORT_APPROACH, label: 'Port roads', kind: 'area' } };
    return { text: `Watch the roads into the port for the ${wanted}`, target: null };
  }
  if (!town) return { text: 'Patrol. Dispatch calls in break-ins and plate hits', target: null };
  const others = (view.tip ?? []).filter((t) => t.name !== town.name).map((t) => t.name);
  if (!beat) return { text: `Cruise the side streets of ${town.name} and watch for people at parked cars${others.length ? `. The tip also named ${named(others)}` : ''}`, target: null };
  if (view.tip?.length) return { text: `Tip: a crew is after a car in ${named(view.tip.map((t) => t.name))}. Get to ${town.name}`, target: beat };
  return { text: `Patrol ${town.name} until a call comes in`, target: beat };
}
