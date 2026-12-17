/**
 * Which keyboard keys do what in a game, and the player's own changes to
 * them. A game lists its actions with their default keys, reads input through
 * `action()` or `keys()`, and hands the same object to the controls sheet, so
 * the sheet always shows what the game uses.
 *
 * Keys are `KeyboardEvent.code` values, so a binding is a place on the
 * keyboard and survives a change of layout.
 */

export type BindAction = {
  id: string;
  /** The name in the sheet and in notes, such as `Jump` or `Aim up`. */
  name: string;
  /** What a key bound to it does, to finish "W now ...": `jumps`, `aims up`. */
  does: string;
  /** Default keys, as `KeyboardEvent.code`. */
  keys: string[];
  /** The action can never be left without a key. */
  required?: boolean;
};

export const SAVE_VERSION = 1;
/** Most keys one action can have. */
export const MAX_KEYS = 4;

export type SavedBindings = { v: typeof SAVE_VERSION; keys: Record<string, string[]> };

/** Where a player's changes are kept. `save(null)` means back to the defaults. */
export type BindingStore = {
  load(): unknown;
  save(value: SavedBindings | null): void;
};

export type Change = { ok: boolean; note: string };

const CODE = /^[A-Za-z0-9]{1,32}$/;
const UNBINDABLE = new Set(['Escape', 'Tab', 'MetaLeft', 'MetaRight', 'OSLeft', 'OSRight', 'ContextMenu', 'Unidentified']);

const SHORT: Record<string, string> = {
  ArrowLeft: '←',
  ArrowRight: '→',
  ArrowUp: '↑',
  ArrowDown: '↓',
  Escape: 'Esc',
  ShiftLeft: 'L Shift',
  ShiftRight: 'R Shift',
  ControlLeft: 'L Ctrl',
  ControlRight: 'R Ctrl',
  AltLeft: 'L Alt',
  AltRight: 'R Alt',
  Backspace: 'Backspace',
  Enter: 'Enter',
  NumpadEnter: 'Num Enter',
  Space: 'Space',
  CapsLock: 'Caps Lock',
  Minus: '-',
  Equal: '=',
  BracketLeft: '[',
  BracketRight: ']',
  Backslash: '\\',
  Semicolon: ';',
  Quote: "'",
  Backquote: '`',
  Comma: ',',
  Period: '.',
  Slash: '/',
  PageUp: 'Page Up',
  PageDown: 'Page Down',
  NumpadAdd: 'Num +',
  NumpadSubtract: 'Num -',
  NumpadMultiply: 'Num *',
  NumpadDivide: 'Num /',
  NumpadDecimal: 'Num .',
};

const SPOKEN: Record<string, string> = {
  ArrowLeft: 'Left arrow',
  ArrowRight: 'Right arrow',
  ArrowUp: 'Up arrow',
  ArrowDown: 'Down arrow',
  ShiftLeft: 'Left Shift',
  ShiftRight: 'Right Shift',
  ControlLeft: 'Left Ctrl',
  ControlRight: 'Right Ctrl',
  AltLeft: 'Left Alt',
  AltRight: 'Right Alt',
};

/** The key as printed on a key cap: `W`, `Space`, an arrow. */
export function keyLabel(code: string): string {
  if (SHORT[code]) return SHORT[code];
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^Numpad[0-9]$/.test(code)) return `Num ${code.slice(6)}`;
  return code;
}

/** The key in a sentence, where an arrow needs words: `Up arrow`. */
export function keyName(code: string): string {
  return SPOKEN[code] ?? keyLabel(code);
}

/** Whether a player may bind this key. Escape is kept for cancelling and pausing, Tab for moving focus. */
export function bindable(code: string): boolean {
  return CODE.test(code) && !UNBINDABLE.has(code);
}

export class Bindings {
  readonly actions: readonly BindAction[];
  private current = new Map<string, string[]>();
  private owner = new Map<string, string>();
  private listeners = new Set<() => void>();
  private store: BindingStore | null = null;

  readonly game: string;

  constructor(game: string, actions: BindAction[]) {
    this.game = game;
    this.actions = actions.map((action) => ({
      ...action,
      keys: [...action.keys.filter((code) => !bindable(code)), ...action.keys.filter(bindable)],
    }));
    this.apply(null);
  }

  /** Reads the player's saved changes from `store` and keeps later ones there. */
  use(store: BindingStore) {
    this.store = store;
    let saved: unknown = null;
    try {
      saved = store.load();
    } catch {
      saved = null;
    }
    this.apply(saved);
    this.changed(false);
  }

  /** Calls `listener` after every change; returns a function that stops it. */
  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  find(id: string): BindAction | undefined {
    return this.actions.find((action) => action.id === id);
  }

  keys(id: string): readonly string[] {
    return this.current.get(id) ?? [];
  }

  /** The action a key does, if any. */
  action(code: string): string | undefined {
    return this.owner.get(code);
  }

  /** Whether any key of the action is in `down`. */
  held(id: string, down: ReadonlySet<string>): boolean {
    return this.keys(id).some((code) => down.has(code));
  }

  /** A key that always stays on its action: Escape, which the sheet itself needs. */
  locked(id: string, code: string): boolean {
    return !bindable(code) && this.keys(id).includes(code);
  }

  labels(id: string): string[] {
    return this.keys(id).map(keyLabel);
  }

  /** The first key of each action joined as held together, `S + Space`; empty when one has no key. */
  combo(ids: string[]): string {
    const first = ids.map((id) => this.keys(id)[0]);
    return first.every(Boolean) ? first.map(keyLabel).join(' + ') : '';
  }

  isDefault(): boolean {
    return this.actions.every((action) => same(action.keys, this.keys(action.id)));
  }

  /**
   * Gives `code` to an action, in place of `replacing` when that is one of its
   * keys. A key does one thing, so it is taken from the action that had it.
   */
  bind(id: string, code: string, replacing?: string): Change {
    const action = this.find(id);
    if (!action) return refuse('That action is not in this game.');
    const key = keyName(code);
    if (!bindable(code)) return refuse(`${key} cannot be used here.`);
    const mine = [...this.keys(id)];
    if (mine.includes(code)) return refuse(`${key} already ${action.does}.`);
    const swap = replacing !== undefined && mine.includes(replacing) ? replacing : undefined;
    if (swap && this.locked(id, swap)) return refuse(`${keyName(swap)} always ${action.does}.`);
    if (!swap && mine.length >= MAX_KEYS) return refuse(`${action.name} already has ${MAX_KEYS} keys. Change one of them instead.`);

    const from = this.find(this.owner.get(code) ?? '');
    const left = from ? this.keys(from.id).filter((one) => one !== code) : [];
    if (from?.required && left.length === 0) {
      return refuse(`${key} is the only key for ${from.name}. Give ${from.name} another key first.`);
    }
    if (from) this.current.set(from.id, left);
    this.current.set(id, swap ? mine.map((one) => (one === swap ? code : one)) : [...mine, code]);
    this.changed(true);
    let note = `${key} now ${action.does}.`;
    if (from) note += ` It no longer ${from.does}.`;
    if (from && left.length === 0) note += ` ${from.name} has no key now.`;
    return { ok: true, note };
  }

  remove(id: string, code: string): Change {
    const action = this.find(id);
    const mine = this.keys(id);
    if (!action || !mine.includes(code)) return refuse('That key is not set.');
    const key = keyName(code);
    if (this.locked(id, code)) return refuse(`${key} always ${action.does}.`);
    if (action.required && mine.length === 1) return refuse(`${action.name} needs at least one key.`);
    const left = mine.filter((one) => one !== code);
    this.current.set(id, left);
    this.changed(true);
    return { ok: true, note: `${key} no longer ${action.does}.${left.length ? '' : ` ${action.name} has no key now.`}` };
  }

  reset(): Change {
    this.apply(null);
    this.changed(true);
    return { ok: true, note: 'Keys are back to the defaults.' };
  }

  /** Only the actions the player changed, so a later change to a default reaches everyone else. */
  toSaved(): SavedBindings {
    const keys: Record<string, string[]> = {};
    for (const action of this.actions) {
      const mine = this.keys(action.id);
      if (!same(action.keys, mine)) keys[action.id] = mine.filter(bindable);
    }
    return { v: SAVE_VERSION, keys };
  }

  /** Takes saved changes, dropping anything that no longer fits this game. */
  apply(raw: unknown) {
    const saved = readSaved(raw);
    const taken = new Set<string>();
    const next = new Map<string, string[]>();
    const claim = (codes: string[]) => {
      const out: string[] = [];
      for (const code of codes) {
        if (taken.has(code) || out.length >= MAX_KEYS) continue;
        taken.add(code);
        out.push(code);
      }
      return out;
    };
    for (const action of this.actions) {
      const fixed = action.keys.filter((code) => !bindable(code));
      next.set(action.id, claim(fixed));
    }
    for (const action of this.actions) {
      const mine = saved?.[action.id];
      if (mine) next.set(action.id, [...next.get(action.id)!, ...claim(mine.filter(bindable))].slice(0, MAX_KEYS));
    }
    for (const action of this.actions) {
      if (saved?.[action.id]) continue;
      next.set(action.id, [...next.get(action.id)!, ...claim(action.keys.filter(bindable))]);
    }
    for (const action of this.actions) {
      if (!action.required || next.get(action.id)!.length > 0) continue;
      const back = action.keys[0];
      if (!back) continue;
      for (const [id, codes] of next) next.set(id, codes.filter((code) => code !== back));
      next.set(action.id, [back]);
    }
    this.current = next;
    this.index();
  }

  private index() {
    this.owner.clear();
    for (const [id, codes] of this.current) for (const code of codes) this.owner.set(code, id);
  }

  private changed(save: boolean) {
    this.index();
    if (save && this.store) {
      try {
        this.store.save(this.isDefault() ? null : this.toSaved());
      } catch {
        // A store that refuses leaves the change in place for this visit.
      }
    }
    for (const listener of this.listeners) listener();
  }
}

function refuse(note: string): Change {
  return { ok: false, note };
}

function same(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((code, i) => code === b[i]);
}

function readSaved(raw: unknown): Record<string, string[]> | null {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return null;
  const value = raw as { v?: unknown; keys?: unknown };
  if (value.v !== SAVE_VERSION || typeof value.keys !== 'object' || value.keys === null || Array.isArray(value.keys)) return null;
  const out: Record<string, string[]> = {};
  for (const [id, codes] of Object.entries(value.keys as Record<string, unknown>)) {
    if (!Array.isArray(codes)) continue;
    out[id] = [...new Set(codes.filter((code): code is string => typeof code === 'string' && CODE.test(code)))];
  }
  return out;
}

type Storage = { getItem(key: string): string | null; setItem(key: string, value: string): void; removeItem(key: string): void };

/**
 * Keeps bindings in this browser's own storage, for a game opened outside
 * tawks. An activity frame has no storage, so there it reads nothing and
 * keeps nothing, and the game runs on its defaults.
 */
export function browserStore(game: string, storage: () => Storage = () => globalThis.localStorage): BindingStore {
  const key = `tawks.controls.${game}`;
  return {
    load() {
      try {
        const text = storage().getItem(key);
        return text ? JSON.parse(text) : null;
      } catch {
        return null;
      }
    },
    save(value) {
      try {
        if (value) storage().setItem(key, JSON.stringify(value));
        else storage().removeItem(key);
      } catch {
        // No storage here.
      }
    },
  };
}

type Settings = {
  readonly settings: { readonly [key: string]: unknown };
  saveSetting(key: string, value: SavedBindings | null): void;
};

/** Keeps bindings with tawks through the activity's settings, one entry per game. */
export function settingsStore(activity: Settings, game: string): BindingStore {
  const key = `controls.${game}`;
  return {
    load: () => activity.settings[key] ?? null,
    save: (value) => activity.saveSetting(key, value),
  };
}
