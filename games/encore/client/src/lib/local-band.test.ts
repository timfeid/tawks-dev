import { describe, expect, it, vi } from 'vitest';
import { Controls, DEFAULT_BINDINGS } from './input';
import {
  defaultLocalBand,
  parseSourceKey,
  resolveLocalSlots,
  sourceKey,
  suggestNextInstrument,
  suggestNextSource,
} from './local-band';
import type { SongInfo } from './types';

const FULL_BAND_SONG: SongInfo = {
  id: 'song-1',
  name: 'Living Room Jam',
  artist: 'The Band',
  album: null,
  year: '2026',
  genre: 'Rock',
  charter: null,
  length_ms: 210_000,
  preview_ms: 0,
  parts: [
    { instrument: 'guitar', intensity: 4 },
    { instrument: 'bass', intensity: 3 },
    { instrument: 'drums', intensity: 5 },
    { instrument: 'keys', intensity: 2 },
    { instrument: 'vocals', intensity: 3 },
  ],
  stems: ['song', 'guitar', 'bass', 'drums', 'keys', 'vocals'],
  art: false,
};

describe('local band configuration (4 instruments + 1 vocalist)', () => {
  it('supports up to 4 local instruments plus 1 simultaneous vocalist (5 local players)', () => {
    const pads = [
      { id: 'Xbox 360 Wireless Controller (P1)', occurrence: 0, label: 'Xbox 360 Wireless Controller (P1)' },
      { id: 'Xbox 360 Wireless Controller (P2)', occurrence: 0, label: 'Xbox 360 Wireless Controller (P2)' },
      { id: 'Xbox 360 Wireless Controller (P3)', occurrence: 0, label: 'Xbox 360 Wireless Controller (P3)' },
      { id: 'Xbox 360 Wireless Controller (P4)', occurrence: 0, label: 'Xbox 360 Wireless Controller (P4)' },
    ];
    const config = defaultLocalBand();
    config.extras = [
      { id: 'p2', name: 'Player 2', instrument: 'bass', difficulty: 'hard', source: { kind: 'pad', id: pads[1].id, occurrence: 0 } },
      { id: 'p3', name: 'Player 3', instrument: 'drums', difficulty: 'expert', source: { kind: 'pad', id: pads[2].id, occurrence: 0 } },
      { id: 'p4', name: 'Player 4', instrument: 'keys', difficulty: 'medium', source: { kind: 'pad', id: pads[3].id, occurrence: 0 } },
      // 5th instrument should be capped out at 4 instruments max.
      { id: 'p5', name: 'Player 5', instrument: 'guitar', difficulty: 'easy', source: { kind: 'keyboard' } },
    ];
    config.vocalist = { enabled: true, name: 'Singer', difficulty: 'hard' };

    const slots = resolveLocalSlots('Tim', { instrument: 'guitar', difficulty: 'expert' }, FULL_BAND_SONG, config, pads);
    expect(slots.instruments).toHaveLength(4);
    expect(slots.instruments.map((s) => s.instrument)).toEqual(['guitar', 'bass', 'drums', 'keys']);
    // Primary auto-pins to Pad 1 when sharing with extras.
    expect(slots.instruments[0].source).toEqual({ kind: 'pad', id: pads[0].id, occurrence: 0 });
    expect(slots.vocalist).toMatchObject({ instrument: 'vocals', difficulty: 'hard', primary: false });
  });

  it('suggests unused controllers and unused instruments cleanly', () => {
    const pads = [
      { id: 'Pad A', occurrence: 0, label: 'Pad A' },
      { id: 'Pad B', occurrence: 0, label: 'Pad B' },
    ];
    expect(suggestNextSource([{ kind: 'pad', id: 'Pad A', occurrence: 0 }], pads)).toEqual({
      kind: 'pad',
      id: 'Pad B',
      occurrence: 0,
    });
    expect(
      suggestNextSource(
        [
          { kind: 'pad', id: 'Pad A', occurrence: 0 },
          { kind: 'pad', id: 'Pad B', occurrence: 0 },
        ],
        pads,
      ),
    ).toEqual({ kind: 'keyboard' });
    expect(suggestNextInstrument(FULL_BAND_SONG, ['guitar', 'bass'])).toBe('drums');

    const roundtrip = parseSourceKey(sourceKey({ kind: 'pad', id: 'Xbox 360:P2', occurrence: 1 }));
    expect(roundtrip).toEqual({ kind: 'pad', id: 'Xbox 360:P2', occurrence: 1 });
  });

  it('isolates per-pad Controls so P1 presses never fire P2 lane', () => {
    const mkPad = (id: string, index: number, pressed: boolean): Gamepad =>
      ({
        id,
        index,
        connected: true,
        mapping: 'standard',
        axes: [0, 0, 0, 0],
        buttons: Array.from({ length: 17 }, (_, i) => ({ pressed: i === 0 && pressed, touched: i === 0 && pressed, value: i === 0 && pressed ? 1 : 0 })),
        timestamp: performance.now(),
        hapticActuators: [],
        vibrationActuator: null,
      }) as unknown as Gamepad;

    vi.stubGlobal('navigator', {
      getGamepads: () => [
        mkPad('Xbox 360 Wireless Controller (P1)', 0, true),
        mkPad('Xbox 360 Wireless Controller (P2)', 1, false),
      ],
    });

    const p1Events: string[] = [];
    const p2Events: string[] = [];
    const c1 = new Controls(DEFAULT_BINDINGS.guitar, (c, down) => p1Events.push(`${c}:${down}`), {
      kind: 'pad',
      id: 'Xbox 360 Wireless Controller (P1)',
      occurrence: 0,
    });
    const c2 = new Controls(DEFAULT_BINDINGS.guitar, (c, down) => p2Events.push(`${c}:${down}`), {
      kind: 'pad',
      id: 'Xbox 360 Wireless Controller (P2)',
      occurrence: 0,
    });

    (c1 as unknown as { poll: () => void }).poll();
    (c2 as unknown as { poll: () => void }).poll();

    expect(p1Events).toEqual(['lane0:true']);
    expect(p2Events).toEqual([]);
    vi.unstubAllGlobals();
  });
});
