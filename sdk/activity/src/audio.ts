import { soundLevel, type Sound } from './protocol.ts';

type Host = { readonly sound: Sound; onSound(listener: (sound: Sound) => void): () => void };

/** Just enough of the Web Audio API to follow the host, so this runs against a stand-in in tests. */
type Context = {
  readonly currentTime: number;
  readonly destination: unknown;
  createGain(): Gain;
};
type Gain = {
  gain: { value: number; setTargetAtTime(value: number, start: number, constant: number): unknown };
  connect(destination: never): unknown;
};

const GLIDE_SECONDS = 0.03;

export type HostOutput<Node> = {
  /** Connect everything the game plays to this instead of the context's destination. */
  node: Node;
  /** The level in force: 0 while the player has tawks silenced or the frame is off screen. */
  readonly level: number;
  /** Calls `listener` with each new level, so a game can stop its audio clock while it is 0. */
  onLevel(listener: (level: number) => void): () => void;
  stop(): void;
};

/**
 * A gain node that follows what the player has tawks set to: their output
 * volume, deafen, and whether the game's frame is on screen. Route a game's
 * whole mix through it and the game obeys all three.
 */
export function hostOutput<C extends Context>(host: Host, ctx: C, destination: unknown = ctx.destination): HostOutput<ReturnType<C['createGain']>> {
  const node = ctx.createGain();
  let level = soundLevel(host.sound);
  node.gain.value = level;
  node.connect(destination as never);
  const listeners = new Set<(level: number) => void>();
  const stop = host.onSound((sound) => {
    const next = soundLevel(sound);
    if (next === level) return;
    level = next;
    node.gain.setTargetAtTime(level, ctx.currentTime, GLIDE_SECONDS);
    for (const listener of listeners) listener(level);
  });
  return {
    node: node as ReturnType<C['createGain']>,
    get level() {
      return level;
    },
    onLevel(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    stop,
  };
}
