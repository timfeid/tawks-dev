/** The keys of the open drive and of Port Run, and the rows their controls sheets show. */

import { Bindings, browserStore, settingsStore, type BindAction } from '@tawks/activity-sdk/bindings';
import type { ControlAction } from '@tawks/activity-sdk/controls';
import type { Activity } from '@tawks/activity-sdk';

const DRIVE: BindAction[] = [
  { id: 'gas', name: 'Gas', does: 'presses the gas', keys: ['KeyW', 'ArrowUp'] },
  { id: 'brake', name: 'Brake', does: 'brakes', keys: ['KeyS', 'ArrowDown'] },
  { id: 'left', name: 'Steer left', does: 'steers left', keys: ['KeyA', 'ArrowLeft'] },
  { id: 'right', name: 'Steer right', does: 'steers right', keys: ['KeyD', 'ArrowRight'] },
  { id: 'drift', name: 'Drift', does: 'drifts', keys: ['Space'] },
  { id: 'honk', name: 'Honk', does: 'honks', keys: ['KeyH'] },
  { id: 'lights', name: 'Lights', does: 'switches the lights', keys: ['KeyL'] },
  { id: 'respawn', name: 'Back on the road', does: 'puts the car back on the road', keys: ['KeyR'] },
];

export const driveKeys = new Bindings('outroads', [
  ...DRIVE,
  { id: 'camera', name: 'Camera', does: 'changes the camera', keys: ['KeyC'] },
  { id: 'photo', name: 'Photo', does: 'opens photo mode', keys: ['KeyP'] },
  { id: 'map', name: 'Places', does: 'opens Places', keys: ['KeyM'] },
  { id: 'units', name: 'Speed units', does: 'switches between mph and km/h', keys: ['KeyU'] },
]);

/** In Port Run the driving keys also walk. */
const ON_FOOT_TOO: Record<string, Pick<BindAction, 'name' | 'does'>> = {
  gas: { name: 'Forward', does: 'goes forward' },
  brake: { name: 'Back', does: 'brakes or walks back' },
  left: { name: 'Left', does: 'goes left' },
  right: { name: 'Right', does: 'goes right' },
};

export const heistKeys = new Bindings('port-run', [
  ...DRIVE.map((action) => ({ ...action, ...ON_FOOT_TOO[action.id] })),
  { id: 'run', name: 'Run', does: 'runs', keys: ['ShiftLeft', 'ShiftRight'] },
  { id: 'crouch', name: 'Crouch', does: 'crouches', keys: ['ControlLeft', 'KeyZ', 'KeyC'] },
  { id: 'interact', name: 'Use', does: 'uses what is in front of you', keys: ['KeyE'] },
  { id: 'torch', name: 'Flashlight', does: 'switches your light', keys: ['KeyF'] },
  { id: 'siren', name: 'Siren', does: 'switches the siren', keys: ['KeyG'] },
  { id: 'spike', name: 'Spikes', does: 'lays spikes', keys: ['KeyB'] },
  { id: 'map', name: 'Map', does: 'opens the map', keys: ['KeyM'] },
]);

export const DRIVE_SHEET: ControlAction[] = [
  {
    label: 'Gas and brake',
    bind: [
      { id: 'gas', label: 'Gas' },
      { id: 'brake', label: 'Brake' },
    ],
    controller: ['RT', 'LT'],
    touch: 'Gas and Brake pedals',
  },
  {
    label: 'Steer',
    bind: [
      { id: 'left', label: 'Left' },
      { id: 'right', label: 'Right' },
    ],
    controller: ['Left stick'],
    touch: 'Left and right arrows',
  },
  { label: 'Drift', bind: 'drift', controller: ['A'], touch: 'Drift button' },
  { label: 'Honk', bind: 'honk', controller: ['B'], touch: 'Horn button' },
  { label: 'Lights', bind: 'lights', controller: ['X'] },
  { label: 'Back on the road', bind: 'respawn', controller: ['Y'] },
  { label: 'Camera', bind: 'camera', controller: ['RB'] },
  { label: 'Photo', bind: 'photo', controller: ['Start'] },
  { label: 'Places', bind: 'map' },
  { label: 'Speed units', bind: 'units' },
];

export const HEIST_SHEET: ControlAction[] = [
  {
    label: 'Drive or walk',
    bind: [
      { id: 'gas', label: 'Forward' },
      { id: 'brake', label: 'Back' },
      { id: 'left', label: 'Left' },
      { id: 'right', label: 'Right' },
    ],
    controller: ['RT', 'LT', 'Left stick'],
    touch: 'Pedals and arrows',
  },
  { label: 'Drift', bind: 'drift', controller: ['A'], touch: 'Drift button' },
  { label: 'Run', bind: 'run', touch: 'Run button' },
  { label: 'Crouch', bind: 'crouch', touch: 'Crouch button' },
  { label: 'Use, get in or out', bind: 'interact', touch: 'Use button' },
  { label: 'Flashlight or spotlight', bind: 'torch', touch: 'Torch button' },
  { label: 'Siren', bind: 'siren', touch: 'Siren button' },
  { label: 'Spikes', bind: 'spike', touch: 'Spikes button' },
  { label: 'Honk', bind: 'honk', controller: ['B'], touch: 'Horn button' },
  { label: 'Headlights', bind: 'lights', controller: ['X'] },
  { label: 'Back on the road', bind: 'respawn', controller: ['Y'], touch: 'Arrow button by the map' },
  { label: 'Map', bind: 'map', touch: 'Map button' },
  { label: 'Work a lock or the wires', keyboard: ['Space'], touch: 'Press and Hold buttons' },
];

/** Reads both games' saved keys: from tawks inside a lobby, from this browser when opened on its own. */
export function loadKeys(activity: Activity | null) {
  driveKeys.use(activity ? settingsStore(activity, 'outroads') : browserStore('outroads'));
  heistKeys.use(activity ? settingsStore(activity, 'port-run') : browserStore('port-run'));
}

let version = $state(0);
driveKeys.subscribe(() => version++);
heistKeys.subscribe(() => version++);

/** The first key of an action as shown in a hint, kept up to date as the player changes it. */
export function keyOf(bindings: Bindings, id: string): string {
  void version;
  return bindings.labels(id)[0] ?? '';
}
