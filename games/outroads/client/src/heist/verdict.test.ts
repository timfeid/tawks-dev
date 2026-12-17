import { describe, expect, it } from 'vitest';
import type { Results } from './protocol';
import { verdict } from './verdict';

const stats = { driven: 0, pursuits: 0, spikes_hit: 0, spin_outs: 0, witnesses: 0, plate_hits: 0, foot_arrests: 0, peak_heat: 0 };
const results = (over: Partial<Results>): Results => ({ outcome: 'delivered', ending: 'delivered', payout: 9000, condition: 1, seconds: 600, stats, thieves: ['a'], cops: ['b'], car: 'dark sedan', ...over });

describe('the verdict', () => {
  it('reads a delivery as a win for the crew and a loss for the police', () => {
    expect(verdict(results({}), 'thief', 15)).toEqual({ title: 'Delivered', won: true, side: 'Your side wins', how: 'The crew got the dark sedan to the port gate with 5:00 left on the clock.' });
    expect(verdict(results({ car: 'dark sedan, visibly damaged' }), 'cop', 15)).toMatchObject({ title: 'The car got away', won: false, side: 'Your side loses', how: 'The crew got the dark sedan to the port gate with 5:00 left on the clock.' });
  });

  it('says what stopped the crew', () => {
    expect(verdict(results({ outcome: 'arrested', ending: 'boxed_in' }), 'cop', 15)).toMatchObject({ title: 'Arrest made', won: true, how: 'Police boxed the car in and kept it stopped for five seconds.' });
    expect(verdict(results({ outcome: 'arrested', ending: 'caught_on_foot' }), 'thief', 15)).toMatchObject({ title: 'Arrested', won: false, how: 'Every thief was caught on foot.' });
    expect(verdict(results({ outcome: 'timeout', ending: 'timeout', car: null }), 'thief', 15).how).toBe('The clock ran out before the crew took a car.');
  });

  it('still reads results from a server that does not say how it ended, and takes no side for a watcher', () => {
    expect(verdict(results({ outcome: 'arrested', ending: undefined }), null, 15)).toEqual({ title: 'Arrested', won: null, side: '', how: 'Police stopped the crew.' });
  });
});
