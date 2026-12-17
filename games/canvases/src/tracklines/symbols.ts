import type { Card, RouteColor } from './types';

/** Every card color has its own shape, so nothing on the board is told apart by color alone. */
export const CARD_HEX: Record<RouteColor, string> = {
  red: '#ef4444',
  orange: '#f97316',
  yellow: '#facc15',
  green: '#22c55e',
  blue: '#3b82f6',
  purple: '#a855f7',
  wild: '#f8fafc',
  any: '#94a3b8',
};

export const CARD_LABEL: Record<RouteColor, string> = {
  red: 'Red',
  orange: 'Orange',
  yellow: 'Yellow',
  green: 'Green',
  blue: 'Blue',
  purple: 'Purple',
  wild: 'Wild',
  any: 'Any color',
};

export const CARD_ORDER: Card[] = ['red', 'orange', 'yellow', 'green', 'blue', 'purple', 'wild'];

const polygon = (points: [number, number][]) => points.map(([x, y], i) => `${i ? 'L' : 'M'}${x} ${y}`).join(' ') + ' Z';
const ring = (sides: number, radius: number, turn = -Math.PI / 2, inner = radius) =>
  Array.from({ length: sides }, (_, i): [number, number] => {
    const r = i % 2 ? inner : radius;
    const angle = turn + (i * 2 * Math.PI) / sides;
    return [+(12 + r * Math.cos(angle)).toFixed(2), +(12 + r * Math.sin(angle)).toFixed(2)];
  });

/** SVG path data in a 24 by 24 box, shared by the HUD and the board's badges. */
export const CARD_SHAPE: Record<RouteColor, string> = {
  red: 'M12 3 A9 9 0 1 1 11.99 3 Z',
  orange: polygon(ring(3, 10.5).map(([x, y]) => [x, y + 2])),
  yellow: polygon(ring(10, 10.5, -Math.PI / 2, 4.6)),
  green: polygon([[4, 4], [20, 4], [20, 20], [4, 20]]),
  blue: polygon(ring(4, 10.5)),
  purple: polygon(ring(6, 10)),
  wild: polygon(ring(8, 10.5, -Math.PI / 2, 3.4)),
  any: 'M12 3 A9 9 0 1 1 11.99 3 Z M12 7.5 A4.5 4.5 0 1 0 12.01 7.5 Z',
};

export const PLAYER_HEX = ['#fb7185', '#38bdf8', '#a3e635', '#fbbf24', '#c084fc'];
