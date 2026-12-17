/** How a finished run reads to one player: a headline for their side, whether they won, and what ended it. */

import type { Results, Role } from './protocol';

export type Verdict = { title: string; won: boolean | null; side: string; how: string };

function clock(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

function how(results: Results, minutes: number): string {
  const car = results.car?.replace(', visibly damaged', '') ?? 'car';
  switch (results.ending ?? results.outcome) {
    case 'delivered':
      return `The crew got the ${car} to the port gate with ${clock(minutes * 60 - results.seconds)} left on the clock.`;
    case 'boxed_in':
      return 'Police boxed the car in and kept it stopped for five seconds.';
    case 'disabled':
      return 'The car could not drive any more, and police reached it with the crew still inside.';
    case 'caught_on_foot':
      return 'Every thief was caught on foot.';
    case 'arrested':
      return 'Police stopped the crew.';
    case 'timeout':
      return results.car ? `The clock ran out before the ${car} reached the port gate.` : 'The clock ran out before the crew took a car.';
  }
}

export function verdict(results: Results, role: Role | null, minutes: number): Verdict {
  const crewWon = results.outcome === 'delivered';
  const won = role ? (role === 'thief') === crewWon : null;
  const cop = role === 'cop';
  const title = results.outcome === 'delivered' ? (cop ? 'The car got away' : 'Delivered') : results.outcome === 'arrested' ? (cop ? 'Arrest made' : 'Arrested') : 'Out of time';
  const side = won === null ? '' : won ? 'Your side wins' : 'Your side loses';
  return { title, won, side, how: how(results, minutes) };
}
