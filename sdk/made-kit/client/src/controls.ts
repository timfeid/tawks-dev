import type { Button, Controls, HudChoices, Input, Look } from './contract';
import { gamepad, settings } from './party/settings';
import { isGameplayTyping } from './party/typing';

type Taps = Required<NonNullable<Input['presses']>>;
/** An input with every field filled in, as this sends it. */
export type FullInput = Required<Omit<Input, 'aim' | 'look' | 'pick' | 'held' | 'presses'>> & {
  aim: Input['aim'];
  look: Look | null;
  pick: number | null;
  held: Record<Button, boolean>;
  presses: Taps;
};

type Dir = 'up' | 'down' | 'left' | 'right';
const DIRS: Dir[] = ['up', 'down', 'left', 'right'];
const VECTORS: Record<Dir, [number, number]> = { up: [0, -1], down: [0, 1], left: [-1, 0], right: [1, 0] };

function directionName(code: string): Dir | null {
  const { keys } = settings();
  for (const dir of DIRS) if (keys[dir].includes(code)) return dir;
  return null;
}

const ALT_KEYS = ['ShiftLeft', 'ShiftRight', 'KeyE'];
const ALT_PAD = 1;
const FIRE_KEYS = ['KeyF'];
const TURN_KEYS: Record<string, number> = { KeyQ: 1, KeyE: -1 };
const PICK_KEYS: Record<string, number> = Object.fromEntries(
  Array.from({ length: 8 }, (_, i) => [
    [`Digit${i + 1}`, i],
    [`Numpad${i + 1}`, i],
  ]).flat() as [string, number][],
);
/** Standard-mapping pad buttons in first person: south jumps, east and the left stick crouch, the triggers fire. */
const FP_PAD: Partial<Record<Button, number[]>> = { action: [7, 5], jump: [0], crouch: [1, 10] };
const PAD_LOOK_SPEED = 2.6;
const KEY_TURN_SPEED = 2.2;
/** Without pointer lock, a cursor this close to a side edge keeps turning the view. */
const EDGE = 0.1;
const EDGE_TURN_SPEED = 2.4;
const MAX_PITCH = 1.45;
const STICK_TAP = 0.5;

export type AimSource = {
  /** The world point under the pointer, or null off the canvas. */
  ground(clientX: number, clientY: number): { x: number; z: number } | null;
  /** Where the viewer's character is now. */
  me(): { x: number; z: number } | null;
  /** Which way the viewer's character faces now, to start a first person view from. */
  myYaw?(): number | null;
};

/** First person mouse look: waiting for a click to capture the pointer, captured, or free (no capture). */
export type LookMode = 'click' | 'locked' | 'free';

type Held = Record<Button, { key: boolean; mouse: boolean; pad: boolean }>;
const source = () => ({ key: false, mouse: false, pad: false });
const released = (): Held => ({ action: source(), alt: source(), jump: source(), crouch: source() });
const noTaps = (): Taps => ({ action: 0, alt: 0, jump: 0, crouch: 0, up: 0, down: 0, left: 0, right: 0, pick: 0 });

/**
 * Keyboard and mouse first, a controller second. WASD or the arrows move,
 * Space or a left click acts, Shift or E is the second button (a right click
 * too, though nothing needs it), and the mouse aims at the floor point under
 * it. Screen up is away from the camera (-z). Every direction tap is counted
 * too, so a tap shorter than a tick still reaches the game.
 *
 * First person (`first_person` games): the mouse looks, with pointer lock
 * when the browser allows it and without it when it does not (moving the
 * mouse over the game turns the view, and holding it near a side edge keeps
 * turning); Q and E turn too. A left click or F fires, Space jumps, C or Ctrl
 * crouches, and the pad's right stick looks.
 *
 * Choices (`choose` games): 1 to 8 pick an option, the arrows move the
 * highlight and Space or Enter picks it; the HUD's buttons pick on a click.
 */
export class MadeControls {
  enabled = false;
  mode: Controls = 'move';
  private keys = new Set<string>();
  private held = released();
  private presses: Taps = noTaps();
  private aim: { x: number; z: number } | null = null;
  private seq = 0;
  private pointer: { x: number; y: number } | null = null;
  private padDown: Record<string, boolean> = {};
  private padStick: Record<Dir, boolean> = { up: false, down: false, left: false, right: false };
  private lastRead = 0;

  look: Look | null = null;
  lookMode: LookMode = 'click';
  private lockRefused = false;

  choices: HudChoices | null = null;
  highlight = 0;
  /** The option this viewer picked for the question with `id`. */
  myPick: { id: number; option: number } | null = null;
  private pick: number | null = null;
  private stickRested = true;

  private press(tap: keyof Taps) {
    this.presses[tap] += 1;
  }

  private get firstPerson() {
    return this.mode === 'first_person';
  }

  private buttonFor(code: string): Button | null {
    const keys = settings().keys as Record<string, string[] | undefined>;
    if (this.firstPerson) {
      if ((keys.jump ?? ['Space']).includes(code)) return 'jump';
      if ((keys.crouch ?? ['ControlLeft', 'KeyC']).includes(code)) return 'crouch';
      if (FIRE_KEYS.includes(code)) return 'action';
      if (code === 'ShiftLeft' || code === 'ShiftRight') return 'alt';
      return null;
    }
    if (keys.action?.includes(code)) return 'action';
    if (ALT_KEYS.includes(code)) return 'alt';
    return null;
  }

  private onKeyDown = (event: KeyboardEvent) => {
    if (event.isComposing || isGameplayTyping(event.target)) {
      this.clear();
      return;
    }
    if (!this.enabled) return;
    if (this.mode === 'choose') return this.chooseKey(event);
    const dir = directionName(event.code);
    if (dir) {
      if (!event.repeat && !this.keys.has(event.code)) this.press(dir);
      this.keys.add(event.code);
      event.preventDefault();
    }
    if (this.firstPerson && event.code in TURN_KEYS) {
      this.keys.add(event.code);
      event.preventDefault();
    }
    const button = this.buttonFor(event.code);
    if (button) {
      if (!event.repeat && !this.held[button].key) this.press(button);
      this.held[button].key = true;
      event.preventDefault();
    }
  };
  private onKeyUp = (event: KeyboardEvent) => {
    this.keys.delete(event.code);
    const button = this.buttonFor(event.code);
    if (button) this.held[button].key = false;
  };
  private onPointerDown = (event: PointerEvent) => {
    this.pointer = { x: event.clientX, y: event.clientY };
    if (!this.enabled || this.mode === 'choose') return;
    if (this.firstPerson && event.button === 0 && this.lookMode === 'click') {
      this.requestLock();
      return;
    }
    const button: Button | null = event.button === 0 ? 'action' : event.button === 2 ? 'alt' : null;
    if (!button) return;
    this.press(button);
    this.held[button].mouse = true;
  };
  private onPointerUp = (event: PointerEvent) => {
    if (event.button === 0) this.held.action.mouse = false;
    if (event.button === 2) this.held.alt.mouse = false;
  };
  private onContextMenu = (event: MouseEvent) => {
    if (this.enabled) event.preventDefault();
  };
  private onPointerMove = (event: PointerEvent) => {
    this.pointer = { x: event.clientX, y: event.clientY };
    if (this.firstPerson && this.lookMode === 'free' && this.enabled && !isGameplayTyping(event.target)) this.turnBy(event.movementX, event.movementY);
  };
  private onMouseMove = (event: MouseEvent) => {
    if (this.firstPerson && this.lookMode === 'locked' && this.enabled && !isGameplayTyping(event.target)) this.turnBy(event.movementX, event.movementY);
  };
  private onPointerLeave = () => {
    this.pointer = null;
  };
  private onBlur = () => this.clear();
  private onLockChange = () => {
    const locked = document.pointerLockElement === this.surface;
    if (locked) this.lookMode = 'locked';
    else if (this.lookMode === 'locked') this.lookMode = this.lockRefused ? 'free' : 'click';
    if (!locked) this.held.action.mouse = false;
  };
  private onLockError = () => {
    this.lockRefused = true;
    this.lookMode = 'free';
  };

  constructor(
    private readonly surface: HTMLElement,
    private readonly aimSource: AimSource,
  ) {
    window.addEventListener('keydown', this.onKeyDown);
    window.addEventListener('keyup', this.onKeyUp);
    window.addEventListener('blur', this.onBlur);
    window.addEventListener('pointerup', this.onPointerUp);
    surface.addEventListener('pointerdown', this.onPointerDown);
    surface.addEventListener('pointermove', this.onPointerMove);
    surface.addEventListener('pointerleave', this.onPointerLeave);
    surface.addEventListener('contextmenu', this.onContextMenu);
    document.addEventListener('mousemove', this.onMouseMove);
    document.addEventListener('pointerlockchange', this.onLockChange);
    document.addEventListener('pointerlockerror', this.onLockError);
  }

  setMode(mode: Controls) {
    if (mode === this.mode) return;
    if (this.firstPerson) this.releaseLock();
    this.mode = mode;
    this.clear();
  }

  /** A new round: the view starts again from the way the character faces. */
  restart() {
    this.look = null;
    this.myPick = null;
    this.choices = null;
  }

  private requestLock() {
    if (this.lockRefused || typeof this.surface.requestPointerLock !== 'function') {
      this.onLockError();
      return;
    }
    try {
      const pending = this.surface.requestPointerLock() as unknown;
      if (pending && typeof (pending as Promise<void>).catch === 'function') (pending as Promise<void>).catch(() => this.onLockError());
    } catch {
      this.onLockError();
    }
  }

  private releaseLock() {
    if (document.pointerLockElement === this.surface) document.exitPointerLock();
  }

  /** Mouse look without capturing the pointer, for anyone who prefers it. */
  freeLook() {
    this.lockRefused = true;
    this.releaseLock();
    this.lookMode = 'free';
  }

  private turnBy(dx: number, dy: number) {
    if (!this.look) return;
    const { sensitivity, invertY } = settings().camera;
    const k = 0.0022 * sensitivity;
    this.look = { yaw: this.look.yaw - dx * k, pitch: clampPitch(this.look.pitch - dy * k * (invertY ? -1 : 1)) };
  }

  private chooseKey(event: KeyboardEvent) {
    const count = this.choices?.options.length ?? 0;
    if (!count) return;
    const picked = PICK_KEYS[event.code];
    if (picked !== undefined) {
      event.preventDefault();
      if (!event.repeat && picked < count) this.choose(picked);
      return;
    }
    const dir = directionName(event.code);
    if (dir) {
      event.preventDefault();
      if (!event.repeat) this.moveHighlight(dir);
      return;
    }
    if ((event.code === 'Space' || event.code === 'Enter') && !event.repeat) {
      if (event.target instanceof HTMLElement && event.target.closest('button')) return;
      event.preventDefault();
      this.choose(this.highlight);
    }
  }

  /** The options are laid out two to a row from four up. */
  private moveHighlight(dir: Dir) {
    const count = this.choices?.options.length ?? 0;
    if (!count) return;
    const columns = count >= 4 ? 2 : 1;
    const rows = Math.ceil(count / columns);
    let column = this.highlight % columns;
    let row = Math.floor(this.highlight / columns);
    if (dir === 'left') column = Math.max(0, column - 1);
    if (dir === 'right') column = Math.min(columns - 1, column + 1);
    if (dir === 'up') row = Math.max(0, row - 1);
    if (dir === 'down') row = Math.min(rows - 1, row + 1);
    this.highlight = Math.min(count - 1, row * columns + column);
  }

  /** Whether this viewer may pick for the question showing now. */
  canChoose() {
    const c = this.choices;
    return !!c && c.open && this.enabled && !(this.myPick && this.myPick.id === c.id);
  }

  /** Picks an option of the question showing, once per question. */
  choose(option: number) {
    const c = this.choices;
    if (!c || !this.canChoose() || option < 0 || option >= c.options.length) return;
    this.pick = option;
    this.myPick = { id: c.id, option };
    this.highlight = option;
    this.press('pick');
  }

  setChoices(choices: HudChoices | null) {
    if (choices && this.choices && choices.id !== this.choices.id) this.highlight = 0;
    this.choices = choices;
  }

  private clear() {
    this.keys.clear();
    this.held = released();
  }

  /** The controls to send now. */
  read(): FullInput {
    const now = performance.now();
    const dt = this.lastRead ? Math.min(0.1, (now - this.lastRead) / 1000) : 0;
    this.lastRead = now;
    if (this.firstPerson && !this.look) {
      const yaw = this.aimSource.myYaw?.();
      if (typeof yaw === 'number') this.look = { yaw, pitch: 0 };
    }
    const idle = { action: false, alt: false, jump: false, crouch: false };
    if (!this.enabled || isGameplayTyping()) {
      this.clear();
      return this.input({ x: 0, z: 0 }, idle);
    }
    let x = 0;
    let z = 0;
    let turn = 0;
    for (const code of this.keys) {
      const dir = directionName(code);
      if (dir) {
        x += VECTORS[dir][0];
        z += VECTORS[dir][1];
      }
      turn += TURN_KEYS[code] ?? 0;
    }
    const pad = gamepad();
    if (pad) {
      const [px = 0, pz = 0, rx = 0, rz = 0] = pad.axes;
      const moved = Math.hypot(px, pz) > settings().pad.deadzone;
      if (this.mode === 'choose') this.padChoose(px, pz, pad);
      else {
        if (moved) {
          x += px;
          z += pz;
        }
        for (const dir of DIRS) {
          const [vx, vz] = VECTORS[dir];
          const down = moved && px * vx + pz * vz > STICK_TAP;
          if (down && !this.padStick[dir]) this.press(dir);
          this.padStick[dir] = down;
        }
      }
      if (this.firstPerson) {
        if (this.look && Math.hypot(rx, rz) > 0.18)
          this.look = { yaw: this.look.yaw - rx * PAD_LOOK_SPEED * dt, pitch: clampPitch(this.look.pitch - rz * PAD_LOOK_SPEED * dt) };
        this.padButtons(pad, FP_PAD);
      } else if (this.mode !== 'choose') {
        const me = this.aimSource.me();
        if (me && Math.hypot(rx, rz) > 0.35) {
          const toward = unit(rx, rz);
          this.aim = { x: me.x + toward.x * PAD_AIM_REACH, z: me.z + toward.z * PAD_AIM_REACH };
        }
        this.padButtons(pad, { action: [settings().pad.action], alt: [ALT_PAD] });
      }
    }
    if (this.firstPerson) {
      if (this.look && turn) this.look = { ...this.look, yaw: this.look.yaw + turn * KEY_TURN_SPEED * dt };
      if (this.look && this.lookMode === 'free' && this.pointer) {
        const rect = this.surface.getBoundingClientRect();
        const across = rect.width ? (this.pointer.x - rect.left) / rect.width : 0.5;
        const edge = across < EDGE ? (EDGE - across) / EDGE : across > 1 - EDGE ? -(across - (1 - EDGE)) / EDGE : 0;
        if (edge) this.look = { ...this.look, yaw: this.look.yaw + Math.max(-1, Math.min(1, edge)) * EDGE_TURN_SPEED * dt };
      }
    } else if (this.pointer && this.mode !== 'choose') {
      const point = this.aimSource.ground(this.pointer.x, this.pointer.y);
      if (point) this.aim = point;
    }
    const length = Math.hypot(x, z);
    const move = this.mode === 'choose' ? { x: 0, z: 0 } : length > 1 ? { x: x / length, z: z / length } : { x, z };
    const isHeld = (button: Button) => Object.values(this.held[button]).some(Boolean);
    return this.input(move, { action: isHeld('action'), alt: isHeld('alt'), jump: isHeld('jump'), crouch: isHeld('crouch') });
  }

  private input(move: { x: number; z: number }, held: Record<Button, boolean>): FullInput {
    return { seq: this.seq, move, aim: this.aim, look: this.firstPerson ? this.look : null, pick: this.pick, held, presses: { ...this.presses } };
  }

  private padButtons(pad: Gamepad, map: Partial<Record<Button, number[]>>) {
    for (const [button, indexes] of Object.entries(map) as [Button, number[]][]) {
      const down = indexes.some((index) => !!pad.buttons[index]?.pressed);
      if (down && !this.padDown[button]) this.press(button);
      this.padDown[button] = down;
      this.held[button].pad = down;
    }
  }

  private padChoose(px: number, pz: number, pad: Gamepad) {
    const reach = Math.max(Math.abs(px), Math.abs(pz));
    if (reach < 0.35) this.stickRested = true;
    else if (this.stickRested && reach > 0.6) {
      this.stickRested = false;
      this.moveHighlight(Math.abs(px) > Math.abs(pz) ? (px > 0 ? 'right' : 'left') : pz > 0 ? 'down' : 'up');
    }
    const down = !!pad.buttons[settings().pad.action]?.pressed;
    if (down && !this.padDown.pick) this.choose(this.highlight);
    this.padDown.pick = down;
  }

  /** Numbers each input that goes out, so the relay can tell old from new. */
  sent() {
    this.seq += 1;
  }

  dispose() {
    this.releaseLock();
    window.removeEventListener('keydown', this.onKeyDown);
    window.removeEventListener('keyup', this.onKeyUp);
    window.removeEventListener('blur', this.onBlur);
    window.removeEventListener('pointerup', this.onPointerUp);
    this.surface.removeEventListener('pointerdown', this.onPointerDown);
    this.surface.removeEventListener('pointermove', this.onPointerMove);
    this.surface.removeEventListener('pointerleave', this.onPointerLeave);
    this.surface.removeEventListener('contextmenu', this.onContextMenu);
    document.removeEventListener('mousemove', this.onMouseMove);
    document.removeEventListener('pointerlockchange', this.onLockChange);
    document.removeEventListener('pointerlockerror', this.onLockError);
    this.clear();
  }
}

const clampPitch = (pitch: number) => Math.min(MAX_PITCH, Math.max(-MAX_PITCH, pitch));

function unit(x: number, z: number) {
  const length = Math.hypot(x, z) || 1;
  return { x: x / length, z: z / length };
}

/** A controller's right stick aims this far ahead of the character. */
const PAD_AIM_REACH = 4;

/** Whether sending `next` after `previous` would change nothing the game reads. */
export function sameInput(previous: FullInput | null, next: FullInput) {
  if (!previous) return false;
  const close = (a: number, b: number, by: number) => Math.abs(a - b) < by;
  const aimSame =
    previous.aim === next.aim ||
    (!!previous.aim && !!next.aim && close(previous.aim.x, next.aim.x, 0.01) && close(previous.aim.z, next.aim.z, 0.01));
  const lookSame =
    previous.look === next.look ||
    (!!previous.look && !!next.look && close(previous.look.yaw, next.look.yaw, 0.002) && close(previous.look.pitch, next.look.pitch, 0.002));
  const buttons: Button[] = ['action', 'alt', 'jump', 'crouch'];
  const taps = Object.keys(next.presses) as (keyof Taps)[];
  return (
    close(previous.move.x, next.move.x, 0.01) &&
    close(previous.move.z, next.move.z, 0.01) &&
    aimSame &&
    lookSame &&
    previous.pick === next.pick &&
    buttons.every((b) => previous.held[b] === next.held[b]) &&
    taps.every((t) => previous.presses[t] === next.presses[t])
  );
}
