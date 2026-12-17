/** What a car's damage means for the person in it, in a line short enough for the HUD. */

import type { VehicleView } from './protocol';

export type CarLine = { text: string; urgent: boolean };

const secs = (s: number) => `${Math.max(1, Math.ceil(s))} s`;

export function carLine(v: VehicleView, units: 'mph' | 'kmh'): CarLine {
  const body = `Car ${Math.round((v.damage.panels.reduce((a, b) => a + b, 0) / 4) * 100)}%`;
  if (v.handling.top_speed <= 0) return { text: `${body}, will not drive`, urgent: true };
  const parts = [body];
  const rims = v.damage.tyres.includes('rim');
  const flats = v.damage.tyres.includes('flat');
  const limp = v.limp ?? null;
  let urgent = false;
  if (limp && limp.finished_in !== null) {
    urgent = true;
    parts.push(rims ? `on the front rims, finished in ${secs(limp.finished_in)} of driving` : `every tyre flat, rims in ${secs(limp.rims_in)}, finished in ${secs(limp.finished_in)} of driving`);
  } else if (limp) parts.push(`flat tyres, on the rims in ${secs(limp.rims_in)} of driving`);
  else if (rims) parts.push('on the rims, it will limp home');
  else if (flats) parts.push('flat tyres');
  if (v.handling.smoke) parts.push(`engine smoking, tops out at ${Math.round(v.handling.top_speed * (units === 'mph' ? 2.23694 : 3.6))} ${units === 'mph' ? 'mph' : 'km/h'}`);
  return { text: parts.join(', '), urgent };
}
