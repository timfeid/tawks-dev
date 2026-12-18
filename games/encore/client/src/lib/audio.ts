import type { Instrument, SongInfo } from './types';

/** A part's stem drops this low while its player is missing, like the band losing them. */
const MISSING_GAIN = 0.06;
/** A stem fades out or back in over about 100 ms, so it never clicks. */
const FADE_TAU = 0.033;
// Each decoded stem is raw audio, tens of megabytes a minute, so only two at once.
const FETCH_AT_ONCE = 2;

let shared: AudioContext | null = null;

export function audioContext() {
  shared ??= new AudioContext({ latencyHint: 'interactive' });
  return shared;
}

/** Browsers hold audio until the page is used; call this from a click. */
export function unlockAudio() {
  void audioContext().resume();
}

/** Which stems carry each part. Bass charts usually play over `rhythm` when there is no bass stem. */
export function stemsFor(instrument: Instrument, song: SongInfo): string[] {
  const has = (stem: string) => song.stems.includes(stem);
  switch (instrument) {
    case 'bass':
      if (has('bass')) return ['bass'];
      return song.parts.some((p) => p.instrument === 'rhythm') ? [] : ['rhythm'];
    case 'drums':
      return ['drums', 'drums_1', 'drums_2', 'drums_3', 'drums_4'].filter(has);
    case 'vocals':
      return ['vocals', 'vocals_1'].filter(has);
    default:
      return has(instrument) ? [instrument] : [];
  }
}

type Group = { buffer: AudioBuffer; gain: GainNode; source: AudioBufferSourceNode | null };

/**
 * Plays a song as a backing mix plus one stem per part someone is playing,
 * all started on the same audio clock so muting a part never drifts.
 */
export class SongPlayer {
  readonly ctx = audioContext();
  private master: GainNode;
  private groups = new Map<Instrument | 'backing', Group>();
  /** Audio-clock seconds at which song time zero is heard. */
  private zero = 0;
  private playing = false;
  private silenced = new Set<Instrument>();

  constructor(volume = 0.9) {
    this.master = this.ctx.createGain();
    this.master.gain.value = volume;
    this.master.connect(this.ctx.destination);
  }

  async load(url: (stem: string) => string, song: SongInfo, parts: Instrument[], onProgress: (done: number, total: number) => void) {
    const owner = new Map<string, Instrument>();
    for (const part of parts) for (const stem of stemsFor(part, song)) owner.set(stem, part);

    const stems = song.stems.filter((s) => s !== 'preview' && s !== 'crowd');
    let done = 0;
    onProgress(0, stems.length);
    // Each stem is added into its group as soon as it decodes, so only the
    // mixes stay in memory rather than every stem at once.
    const mixes = new Map<Instrument | 'backing', AudioBuffer>();
    const queue = stems.slice();
    const worker = async () => {
      for (let stem = queue.shift(); stem; stem = queue.shift()) {
        const response = await fetch(url(stem));
        if (!response.ok) throw new Error(`The ${stem} track did not load`);
        const buffer = await this.ctx.decodeAudioData(await response.arrayBuffer());
        const key = owner.get(stem) ?? 'backing';
        mixes.set(key, mixInto(this.ctx, mixes.get(key), buffer));
        onProgress(++done, stems.length);
      }
    };
    await Promise.all(Array.from({ length: FETCH_AT_ONCE }, worker));

    for (const [key, buffer] of mixes) {
      const gain = this.ctx.createGain();
      gain.connect(this.master);
      this.groups.set(key, { buffer, gain, source: null });
    }
  }

  /** Starts so song time zero lands `inMs` from now; a negative value joins a song already playing. */
  start(inMs: number) {
    this.stop();
    const now = this.ctx.currentTime;
    this.zero = now + inMs / 1000;
    const when = Math.max(now + 0.05, this.zero);
    const offset = when - this.zero;
    for (const group of this.groups.values()) {
      const source = this.ctx.createBufferSource();
      source.buffer = group.buffer;
      source.connect(group.gain);
      source.start(when, offset);
      group.source = source;
    }
    this.playing = true;
  }

  stop() {
    for (const group of this.groups.values()) {
      try {
        group.source?.stop();
      } catch {
        // Already stopped.
      }
      group.source = null;
    }
    this.playing = false;
  }

  dispose() {
    this.stop();
    this.master.disconnect();
    this.groups.clear();
  }

  /** Drops a part's stem, or brings it back, when song time `atSongMs` is heard; right away without one. */
  setMissing(part: Instrument, missing: boolean, atSongMs?: number) {
    const group = this.groups.get(part);
    if (!group || this.silenced.has(part)) return;
    const now = this.ctx.currentTime;
    const at = atSongMs === undefined || !this.playing ? now : Math.max(now, this.contextTime(atSongMs));
    group.gain.gain.cancelScheduledValues(at);
    group.gain.gain.setTargetAtTime(missing ? MISSING_GAIN : 1, at, FADE_TAU);
  }

  /** Keeps a part's stem silent for this player, whatever the band does. */
  silence(part: Instrument) {
    this.silenced.add(part);
    const group = this.groups.get(part);
    group?.gain.gain.setTargetAtTime(0, this.ctx.currentTime, FADE_TAU);
  }

  /** A part's stem gain right now, for tests. */
  gainOf(part: Instrument | 'backing') {
    return this.groups.get(part)?.gain.gain.value ?? null;
  }

  /** The audio-clock time, in seconds, at which song time `songMs` plays. */
  contextTime(songMs: number) {
    return this.zero + songMs / 1000;
  }

  setVolume(volume: number) {
    this.master.gain.setTargetAtTime(volume, this.ctx.currentTime, 0.02);
  }

  /** The song time being heard at `performanceTime`, in milliseconds. */
  songTime(performanceTime = performance.now()) {
    if (!this.playing) return -Infinity;
    return (heardAt(this.ctx, performanceTime) - this.zero) * 1000;
  }
}

/** The audio-clock time, in seconds, reaching the speakers at `performanceTime`, read straight from the browser. */
export function rawHeardAt(ctx: AudioContext, performanceTime: number) {
  const stamp = ctx.getOutputTimestamp?.();
  if (stamp && stamp.contextTime && stamp.performanceTime) {
    return stamp.contextTime + (performanceTime - stamp.performanceTime) / 1000;
  }
  const latency = (ctx.outputLatency || 0) + (ctx.baseLatency || 0);
  return ctx.currentTime - latency + (performanceTime - performance.now()) / 1000;
}

/** A jump this large is a new device or a stall, not jitter, so the clock follows it at once. */
const CLOCK_SNAP_MS = 25;
const CLOCK_SMOOTHING = 0.05;
const CLOCK_SAMPLE_EVERY_MS = 4;

/**
 * Maps page time to the audio being heard. The browser's output timestamps
 * only move once per audio callback, so each reading jitters by a few
 * milliseconds; following them slowly keeps notes steady while still
 * tracking the sound card's clock over a whole song.
 */
export class AudioClock {
  /** Heard audio time minus page time, in milliseconds. */
  private offset: number | null = null;
  private sampledAt = -Infinity;

  constructor(private read: (performanceTime: number) => number) {}

  /** Throws away the estimate, for a new output device. */
  reset() {
    this.offset = null;
    this.sampledAt = -Infinity;
  }

  sample(now: number) {
    const measured = this.read(now) * 1000 - now;
    this.sampledAt = now;
    if (this.offset === null || Math.abs(measured - this.offset) > CLOCK_SNAP_MS) this.offset = measured;
    else this.offset += (measured - this.offset) * CLOCK_SMOOTHING;
  }

  /** Seconds of audio-clock time heard at `performanceTime`. */
  heardAt(performanceTime: number, now = performance.now()) {
    if (this.offset === null || now - this.sampledAt >= CLOCK_SAMPLE_EVERY_MS) this.sample(now);
    return (performanceTime + this.offset!) / 1000;
  }
}

const clocks = new WeakMap<AudioContext, AudioClock>();

function clockFor(ctx: AudioContext) {
  let clock = clocks.get(ctx);
  if (!clock) {
    clock = new AudioClock((t) => rawHeardAt(ctx, t));
    clocks.set(ctx, clock);
    const reset = () => clock!.reset();
    navigator.mediaDevices?.addEventListener?.('devicechange', reset);
    (ctx as AudioContext & EventTarget).addEventListener?.('sinkchange', reset);
  }
  return clock;
}

/** The audio-clock time that reaches the speakers at `performanceTime`. */
export function heardAt(ctx: AudioContext, performanceTime: number) {
  return clockFor(ctx).heardAt(performanceTime);
}

/** The output delay the browser reports for this device, in milliseconds, or null when it reports none. */
export function reportedLatencyMs(ctx: AudioContext = audioContext()) {
  const total = (ctx.outputLatency || 0) + (ctx.baseLatency || 0);
  return total > 0 ? Math.round(total * 1000) : null;
}

/** Calls `onChange` when the output device may have changed; returns a stop function. */
export function watchOutputDevice(onChange: () => void) {
  const ctx = audioContext();
  navigator.mediaDevices?.addEventListener?.('devicechange', onChange);
  (ctx as AudioContext & EventTarget).addEventListener?.('sinkchange', onChange);
  return () => {
    navigator.mediaDevices?.removeEventListener?.('devicechange', onChange);
    (ctx as AudioContext & EventTarget).removeEventListener?.('sinkchange', onChange);
  };
}

/** Adds `buffer` into `into`, growing it when the new stem runs longer. */
function mixInto(ctx: AudioContext, into: AudioBuffer | undefined, buffer: AudioBuffer): AudioBuffer {
  if (!into) return buffer;
  let out = into;
  if (buffer.length > into.length || buffer.numberOfChannels > into.numberOfChannels) {
    out = ctx.createBuffer(Math.max(into.numberOfChannels, buffer.numberOfChannels), Math.max(into.length, buffer.length), ctx.sampleRate);
    for (let c = 0; c < out.numberOfChannels; c++) {
      out.getChannelData(c).set(into.getChannelData(Math.min(c, into.numberOfChannels - 1)));
    }
  }
  for (let c = 0; c < out.numberOfChannels; c++) {
    const target = out.getChannelData(c);
    const source = buffer.getChannelData(Math.min(c, buffer.numberOfChannels - 1));
    for (let i = 0; i < source.length; i++) target[i] += source[i];
  }
  return out;
}

/** A muted-string scratch for a strum with nothing to play. */
export function playScratch(volume = 0.5) {
  const ctx = audioContext();
  const now = ctx.currentTime;
  const length = Math.floor(ctx.sampleRate * 0.14);
  const buffer = ctx.createBuffer(1, length, ctx.sampleRate);
  const data = buffer.getChannelData(0);
  for (let i = 0; i < length; i++) data[i] = (Math.random() * 2 - 1) * (1 - i / length) ** 2;
  const noise = ctx.createBufferSource();
  noise.buffer = buffer;
  const band = ctx.createBiquadFilter();
  band.type = 'bandpass';
  band.frequency.setValueAtTime(2400, now);
  band.frequency.exponentialRampToValueAtTime(700, now + 0.12);
  band.Q.value = 1.2;
  const thump = ctx.createOscillator();
  thump.type = 'square';
  thump.frequency.setValueAtTime(130, now);
  thump.frequency.exponentialRampToValueAtTime(70, now + 0.08);
  const thumpGain = ctx.createGain();
  thumpGain.gain.setValueAtTime(volume * 0.25, now);
  thumpGain.gain.exponentialRampToValueAtTime(0.0001, now + 0.09);
  const gain = ctx.createGain();
  gain.gain.value = volume;
  noise.connect(band).connect(gain).connect(ctx.destination);
  thump.connect(thumpGain).connect(ctx.destination);
  noise.start(now);
  thump.start(now);
  thump.stop(now + 0.1);
}

/** Schedules metronome clicks and returns the audio-clock time of each. */
export function scheduleClicks(count: number, everyMs: number, leadMs = 600) {
  const ctx = audioContext();
  const first = ctx.currentTime + leadMs / 1000;
  const times: number[] = [];
  for (let i = 0; i < count; i++) {
    const at = first + (i * everyMs) / 1000;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.frequency.value = i % 4 === 0 ? 1320 : 880;
    gain.gain.setValueAtTime(0.0001, at);
    gain.gain.exponentialRampToValueAtTime(0.5, at + 0.002);
    gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.06);
    osc.connect(gain).connect(ctx.destination);
    osc.start(at);
    osc.stop(at + 0.08);
    times.push(at);
  }
  return times;
}

/**
 * Streams a short preview from the middle of a song while browsing the lobby.
 * Uses the song's dedicated `preview` stem if one exists, otherwise mixes the
 * playable stems and jumps to the authored `preview_ms` or ~45% into the track.
 */
export class SongPreview {
  private abort: AbortController | null = null;
  private sources: AudioBufferSourceNode[] = [];
  private gain: GainNode | null = null;
  private fadeTimer: ReturnType<typeof setTimeout> | null = null;
  private songId: string | null = null;

  get currentSongId() {
    return this.songId;
  }

  async play(
    url: (stem: string) => string,
    song: SongInfo,
    volume: number,
    onState?: (state: 'loading' | 'playing' | 'idle') => void,
  ) {
    this.stop();
    const ac = new AbortController();
    this.abort = ac;
    this.songId = song.id;
    onState?.('loading');

    const hasPreviewStem = song.stems.includes('preview');
    const stems = hasPreviewStem
      ? ['preview']
      : song.stems.filter((s) => s !== 'preview' && s !== 'crowd');
    if (!stems.length) {
      onState?.('idle');
      return;
    }

    try {
      const ctx = audioContext();
      if (ctx.state === 'suspended') {
        await ctx.resume().catch(() => {});
      }
      let mixed: AudioBuffer | null = null;
      const queue = stems.slice();
      const worker = async () => {
        for (let stem = queue.shift(); stem; stem = queue.shift()) {
          if (ac.signal.aborted) return;
          const res = await fetch(url(stem), { signal: ac.signal });
          if (!res.ok) continue;
          const raw = await res.arrayBuffer();
          if (ac.signal.aborted) return;
          const decoded = await ctx.decodeAudioData(raw);
          if (ac.signal.aborted) return;
          mixed = mixInto(ctx, mixed, decoded);
        }
      };
      await Promise.all(Array.from({ length: FETCH_AT_ONCE }, worker));
      if (ac.signal.aborted || !mixed) {
        if (!ac.signal.aborted) onState?.('idle');
        return;
      }

      const buf: AudioBuffer = mixed;
      const durationSec = buf.duration;
      const previewLenSec = Math.min(25, Math.max(8, durationSec));
      let startSec = 0;
      if (!hasPreviewStem) {
        if (song.preview_ms > 5_000 && song.preview_ms / 1000 < durationSec - 10) {
          startSec = song.preview_ms / 1000;
        } else {
          // Jump to the middle (~45%) of the song so players hear the meat of the track.
          startSec = Math.max(0, Math.min(durationSec * 0.45, durationSec - previewLenSec));
        }
      }

      const gain = ctx.createGain();
      const targetVol = Math.max(0.05, Math.min(1, volume * 0.65));
      const now = ctx.currentTime;
      gain.gain.setValueAtTime(0.0001, now);
      gain.gain.linearRampToValueAtTime(targetVol, now + 0.7);
      const playableSec = Math.max(2, Math.min(previewLenSec, durationSec - startSec));
      const fadeOutStart = now + Math.max(1, playableSec - 1.5);
      gain.gain.setValueAtTime(targetVol, fadeOutStart);
      gain.gain.linearRampToValueAtTime(0.0001, now + playableSec);
      gain.connect(ctx.destination);

      const src = ctx.createBufferSource();
      src.buffer = buf;
      src.connect(gain);
      src.start(now, startSec, playableSec);
      this.gain = gain;
      this.sources = [src];
      onState?.('playing');

      this.fadeTimer = setTimeout(() => {
        if (this.abort === ac) {
          this.stop();
          onState?.('idle');
        }
      }, playableSec * 1000 + 100);
    } catch {
      if (!ac.signal.aborted) onState?.('idle');
    }
  }

  setVolume(volume: number) {
    if (!this.gain) return;
    const ctx = audioContext();
    const targetVol = Math.max(0.05, Math.min(1, volume * 0.65));
    this.gain.gain.setTargetAtTime(targetVol, ctx.currentTime, 0.05);
  }

  stop() {
    if (this.abort) {
      this.abort.abort();
      this.abort = null;
    }
    if (this.fadeTimer) {
      clearTimeout(this.fadeTimer);
      this.fadeTimer = null;
    }
    for (const src of this.sources) {
      try {
        src.stop();
      } catch {
        // Already stopped.
      }
    }
    this.sources = [];
    if (this.gain) {
      try {
        this.gain.disconnect();
      } catch {
        // Already disconnected.
      }
      this.gain = null;
    }
    this.songId = null;
  }
}
