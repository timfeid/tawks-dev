import type { ConnectedPadInfo, InputSource } from './input';
import type { Difficulty, Instrument, PartChoice, Progress, SongInfo } from './types';

export const MAX_LOCAL_INSTRUMENTS = 4;

export type BandInstrument = Exclude<Instrument, 'vocals'>;

export type LocalBandMember = {
  id: string;
  name: string;
  instrument: BandInstrument;
  difficulty: Difficulty;
  source: InputSource;
};

export type LocalVocalist = {
  enabled: boolean;
  name: string;
  difficulty: Difficulty;
};

export type LocalBandConfig = {
  /** Input device for the primary player when playing alongside extra local band members. */
  primarySource: InputSource;
  /** Extra local instrument players (total local instruments capped at 4). */
  extras: LocalBandMember[];
  /** Simultaneous local vocalist (1 mic vocalist alongside up to 4 instruments = 5 local players). */
  vocalist: LocalVocalist;
};

export type ActiveLocalSlot = {
  id: string;
  name: string;
  instrument: Instrument;
  difficulty: Difficulty;
  source: InputSource;
  primary: boolean;
};

export type LocalRunResult = {
  id: string;
  name: string;
  instrument: Instrument;
  difficulty: Difficulty;
  primary: boolean;
  progress: Progress;
};

export function defaultLocalBand(): LocalBandConfig {
  return {
    primarySource: { kind: 'any' },
    extras: [],
    vocalist: {
      enabled: false,
      name: 'Vocals',
      difficulty: 'medium',
    },
  };
}

export function sourceKey(source: InputSource): string {
  switch (source.kind) {
    case 'any':
      return 'any';
    case 'keyboard':
      return 'keyboard';
    case 'pad':
      return `pad:${source.occurrence ?? 0}:${source.id}`;
  }
}

export function parseSourceKey(key: string): InputSource {
  if (key === 'any') return { kind: 'any' };
  if (key === 'keyboard') return { kind: 'keyboard' };
  if (key.startsWith('pad:')) {
    const rest = key.slice(4);
    const sep = rest.indexOf(':');
    if (sep >= 0) {
      const occ = Number.parseInt(rest.slice(0, sep), 10);
      return { kind: 'pad', occurrence: Number.isFinite(occ) ? occ : 0, id: rest.slice(sep + 1) };
    }
  }
  return { kind: 'any' };
}

export function nonVocalInstruments(song: SongInfo | null): BandInstrument[] {
  if (!song) return [];
  return song.parts
    .map((p) => p.instrument)
    .filter((i): i is BandInstrument => i !== 'vocals');
}

export function songHasVocals(song: SongInfo | null): boolean {
  return !!song?.parts.some((p) => p.instrument === 'vocals');
}

/** Pick an unassigned controller first, then keyboard, for a newly added local band member. */
export function suggestNextSource(
  usedSources: InputSource[],
  pads: ConnectedPadInfo[],
): InputSource {
  const used = new Set(usedSources.map(sourceKey));
  for (const pad of pads) {
    const candidate: InputSource = { kind: 'pad', id: pad.id, occurrence: pad.occurrence };
    if (!used.has(sourceKey(candidate))) return candidate;
  }
  if (!used.has('keyboard')) return { kind: 'keyboard' };
  return { kind: 'any' };
}

/** Pick an unpicked non-vocal instrument on this song, or fall back to the first one. */
export function suggestNextInstrument(
  song: SongInfo,
  taken: Instrument[],
): BandInstrument | null {
  const available = nonVocalInstruments(song);
  if (!available.length) return null;
  const used = new Set(taken);
  return available.find((inst) => !used.has(inst)) ?? available[0];
}

/**
 * Resolves the active local slots for a song:
 * - Up to 4 instrument lanes (primary if non-vocal + extras whose instrument exists on the song)
 * - Up to 1 vocalist (primary if vocals, or local vocalist toggle if the song has vocals)
 */
export function resolveLocalSlots(
  primaryName: string,
  primaryPart: PartChoice | null,
  song: SongInfo,
  config: LocalBandConfig,
  pads: ConnectedPadInfo[] = [],
): { instruments: ActiveLocalSlot[]; vocalist: ActiveLocalSlot | null } {
  const availableInsts = new Set(nonVocalInstruments(song));
  const instruments: ActiveLocalSlot[] = [];
  let vocalist: ActiveLocalSlot | null = null;

  const extraCount = config.extras.filter((e) => availableInsts.has(e.instrument)).length;
  // When multiple local instrument players share the machine and primary is still on 'any',
  // automatically pin primary to the first connected controller (or keyboard) so inputs stay cleanly split.
  let primarySource = config.primarySource;
  if (primaryPart && primaryPart.instrument !== 'vocals' && extraCount > 0 && primarySource.kind === 'any') {
    if (pads.length > 0) {
      primarySource = { kind: 'pad', id: pads[0].id, occurrence: pads[0].occurrence };
    } else {
      primarySource = { kind: 'keyboard' };
    }
  }

  if (primaryPart) {
    if (primaryPart.instrument === 'vocals') {
      if (songHasVocals(song)) {
        vocalist = {
          id: 'primary',
          name: primaryName,
          instrument: 'vocals',
          difficulty: primaryPart.difficulty,
          source: { kind: 'any' },
          primary: true,
        };
      }
    } else if (availableInsts.has(primaryPart.instrument)) {
      instruments.push({
        id: 'primary',
        name: primaryName,
        instrument: primaryPart.instrument,
        difficulty: primaryPart.difficulty,
        source: primarySource,
        primary: true,
      });
    }
  }

  for (const extra of config.extras) {
    if (instruments.length >= MAX_LOCAL_INSTRUMENTS) break;
    if (!availableInsts.has(extra.instrument)) continue;
    instruments.push({
      id: extra.id,
      name: extra.name,
      instrument: extra.instrument,
      difficulty: extra.difficulty,
      source: extra.source,
      primary: false,
    });
  }

  if (!vocalist && config.vocalist.enabled && songHasVocals(song)) {
    vocalist = {
      id: 'local-vocals',
      name: config.vocalist.name.trim() || 'Vocals',
      instrument: 'vocals',
      difficulty: config.vocalist.difficulty,
      source: { kind: 'any' },
      primary: false,
    };
  }

  return { instruments, vocalist };
}
