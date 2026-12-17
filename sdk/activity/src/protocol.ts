/** Messages between a game in an activity frame and the tawks page around it. */

export const PROTOCOL = 'tawks.activity';
export const VERSION = 1;

/** Largest move a game may send, as JSON. */
export const MAX_INPUT_BYTES = 16 * 1024;
/** Moves a game may send per second, with bursts up to twice that. */
export const SENDS_PER_SECOND = 20;

/**
 * While a player sings, the game says so this often; tawks unmutes their
 * lobby mic once it has not heard for SINGING_TIMEOUT_MS, so a frame that
 * dies never leaves anyone muted.
 */
export const SINGING_HEARTBEAT_MS = 2_000;
export const SINGING_TIMEOUT_MS = 5_000;

/** Longest status line a game may show, in characters. */
export const PRESENCE_TEXT_MAX = 128;

/**
 * What the player is doing in the game, shown in their status and on their
 * profile card: `details` and `state` are short lines, `started_at` is Unix
 * time in milliseconds for an elapsed timer. `party` says the player is one
 * of `size` people playing together, out of the `max` the game takes.
 */
export type Presence = { details: string | null; state: string | null; started_at: number | null; party?: Party | null };
export type Party = { size: number; max: number };
export const PARTY_MAX = 64;

export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

export type Me = { id: string };
export type Lobby = { id: string };

/** Posted by the game to window.parent until tawks answers. */
export type Hello = { protocol: typeof PROTOCOL; version: number; type: 'hello' };
/** Posted by tawks to the frame, carrying the port all later messages use. */
export type Welcome = { protocol: typeof PROTOCOL; version: number; type: 'welcome' };

/** Whether the player's microphone is feeding the game pitch. */
export type MicrophoneState = 'on' | 'off' | 'denied' | 'unavailable';

/**
 * What the player is singing, worked out by tawks: the game gets pitch and
 * loudness, never the sound itself. `t` is Unix time in milliseconds; `hz` is
 * null when nothing pitched is heard.
 */
export type PitchSample = { t: number; hz: number | null; level: number };

/**
 * Small per-player settings a game keeps with tawks, such as its key
 * bindings, since a frame has no storage of its own. tawks keeps them for
 * this player and this game in the browser they play in.
 */
export type Settings = { [key: string]: Json };
export const SETTING_KEY = /^[A-Za-z0-9_.-]{1,64}$/;
/** Largest single setting, as JSON. */
export const MAX_SETTING_BYTES = 4 * 1024;
/** Most settings one game may keep for a player. */
export const MAX_SETTINGS = 16;

/**
 * How loud the game may be, as the player has tawks set: `volume` is their
 * output level from 0 to 1, `muted` is true while they have silenced tawks
 * (deafened), and `hidden` is true while the game's frame is not on screen.
 * A frame cannot see any of this for itself, so tawks sends it when the game
 * starts and again whenever it changes.
 */
export type Sound = { volume: number; muted: boolean; hidden: boolean };
export const SOUND_ON: Sound = { volume: 1, muted: false, hidden: false };

/** A sound state as received, with anything missing or malformed read as full volume, not muted, on screen. */
export function readSound(raw: unknown): Sound {
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return { ...SOUND_ON };
  const { volume, muted, hidden } = raw as Record<string, unknown>;
  return {
    volume: typeof volume === 'number' && Number.isFinite(volume) ? Math.min(1, Math.max(0, volume)) : 1,
    muted: muted === true,
    hidden: hidden === true,
  };
}

/** The gain a game should put on everything it plays: 0 while muted or hidden, else the volume. */
export function soundLevel(sound: Sound): number {
  return sound.muted || sound.hidden ? 0 : sound.volume;
}

export type HostMessage =
  /** `settings` is missing from a tawks page older than settings, and `sound` from one older than sound. */
  | { type: 'init'; me: Me; lobby: Lobby | null; state: Json; settings?: Settings; sound?: Sound }
  | { type: 'sound'; sound: Sound }
  /**
   * The player's push-to-talk key (`KeyboardEvent.key` in lower case) or
   * mouse button (`mouse3`..`mouse5`), or null when push-to-talk is off. Key
   * presses inside the frame never reach tawks, so the SDK reports this one.
   */
  | { type: 'push_to_talk'; binding: string | null }
  | { type: 'state'; state: Json }
  | { type: 'microphone'; state: MicrophoneState }
  /** Whether the game is full screen, including when the player leaves with Escape. */
  | { type: 'fullscreen'; on: boolean }
  | { type: 'pitch'; samples: PitchSample[] }
  | { type: 'result'; id: number; ok: true }
  | { type: 'result'; id: number; ok: false; error: string };

export type GameMessage =
  | { type: 'send'; id: number; input: Json }
  | { type: 'push_to_talk'; down: boolean }
  /** Asks tawks to start or stop sending pitch; tawks asks the player first. */
  | { type: 'microphone'; on: boolean }
  /**
   * Asks tawks to put the game full screen, or to leave it. A frame cannot do
   * this for itself, so tawks takes the panel around it full screen instead.
   */
  | { type: 'fullscreen'; on: boolean }
  | { type: 'call'; id: number; action: string; inputs: { [key: string]: Json } }
  /** What the player is doing, for their status; null clears it. */
  | { type: 'presence'; presence: Presence | null }
  /** The player is singing (repeated as a heartbeat), or has stopped; tawks may mute their lobby mic meanwhile. */
  | { type: 'singing'; on: boolean }
  /** Keeps one setting for this player; null forgets it. */
  | { type: 'setting'; key: string; value: Json };

/** Action ids a game may call: one of its own workflow's actions. */
export const ACTION_ID = /^[A-Za-z0-9_.:-]{1,128}$/;

function readParty(raw: unknown): Party | null | undefined {
  if (raw === undefined || raw === null) return null;
  if (typeof raw !== 'object' || Array.isArray(raw)) return undefined;
  const { size, max } = raw as Record<string, unknown>;
  const whole = (n: unknown): n is number => typeof n === 'number' && Number.isInteger(n);
  if (!whole(size) || !whole(max) || max < 1 || max > PARTY_MAX || size < 1 || size > max) return undefined;
  return { size, max };
}

/** A game's presence, checked; undefined when it is malformed. */
export function readPresence(raw: unknown): Presence | null | undefined {
  if (raw === null) return null;
  if (typeof raw !== 'object' || Array.isArray(raw)) return undefined;
  const value = raw as Record<string, unknown>;
  const text = (field: unknown) => {
    if (field === undefined || field === null) return null;
    if (typeof field !== 'string') return undefined;
    const trimmed = field.trim().slice(0, PRESENCE_TEXT_MAX);
    return trimmed || null;
  };
  const details = text(value.details);
  const state = text(value.state);
  const started = value.started_at;
  if (details === undefined || state === undefined) return undefined;
  if (started !== undefined && started !== null && !(typeof started === 'number' && Number.isFinite(started) && started > 0)) {
    return undefined;
  }
  if (!details && !state) return null;
  const party = readParty(value.party);
  if (party === undefined) return undefined;
  const presence: Presence = { details, state, started_at: typeof started === 'number' ? Math.round(started) : null };
  if (party) presence.party = party;
  return presence;
}

/** Saved settings as read back from storage, with anything malformed dropped. */
export function readSettings(raw: unknown): Settings {
  const out: Settings = {};
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) return out;
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    if (Object.keys(out).length >= MAX_SETTINGS) break;
    if (SETTING_KEY.test(key) && value !== null && value !== undefined) out[key] = value as Json;
  }
  return out;
}

/** `settings` with one entry set or, for null, forgotten; undefined when the game asks for more than it may keep. */
export function withSetting(settings: Settings, key: unknown, value: unknown): Settings | undefined {
  if (typeof key !== 'string' || !SETTING_KEY.test(key)) return undefined;
  const next = { ...settings };
  delete next[key];
  if (value === null || value === undefined) return next;
  let encoded: string | undefined;
  try {
    encoded = JSON.stringify(value);
  } catch {
    encoded = undefined;
  }
  if (encoded === undefined || new TextEncoder().encode(encoded).length > MAX_SETTING_BYTES) return undefined;
  if (Object.keys(next).length >= MAX_SETTINGS) return undefined;
  next[key] = JSON.parse(encoded) as Json;
  return next;
}

export function isHello(data: unknown): data is Hello {
  return (
    typeof data === 'object' &&
    data !== null &&
    (data as Hello).protocol === PROTOCOL &&
    (data as Hello).type === 'hello'
  );
}

export function isWelcome(data: unknown): data is Welcome {
  return (
    typeof data === 'object' &&
    data !== null &&
    (data as Welcome).protocol === PROTOCOL &&
    (data as Welcome).type === 'welcome'
  );
}

/** `MouseEvent.button` as a push-to-talk binding: middle is mouse3, back and forward mouse4 and mouse5. */
export function mouseBinding(button: number): string {
  return ['mouse1', 'mouse3', 'mouse2', 'mouse4', 'mouse5'][button] ?? `mouse${button + 1}`;
}
