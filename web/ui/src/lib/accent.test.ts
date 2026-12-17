import assert from 'node:assert/strict';
import { test } from 'node:test';
import { accentStyle, accentTokens, contrastRatio, parseAccent, type AccentTheme } from './accent.ts';

const NHL_CLUBS: Record<string, string> = {
  ANA: '#F47A38',
  BOS: '#FFB81C',
  BUF: '#003087',
  CGY: '#C8102E',
  CAR: '#CE1126',
  CHI: '#CF0A2C',
  COL: '#6F263D',
  CBJ: '#CE1126',
  DAL: '#006847',
  DET: '#CE1126',
  EDM: '#FF4C00',
  FLA: '#C8102E',
  LAK: '#A2AAAD',
  MIN: '#154734',
  MTL: '#AF1E2D',
  NSH: '#FFB81C',
  NJD: '#CE1126',
  NYI: '#00539B',
  NYR: '#0038A8',
  OTT: '#DA1A32',
  PHI: '#F74902',
  PIT: '#FCB514',
  SJS: '#006D75',
  SEA: '#99D9D9',
  STL: '#002F87',
  TBL: '#002868',
  TOR: '#00205B',
  UTA: '#6CACE4',
  VAN: '#00205B',
  VGK: '#B4975A',
  WSH: '#C8102E',
  WPG: '#AC162C',
};

const HOSTILE = [
  '#000000',
  '#ffffff',
  '#0000ff',
  '#ff0000',
  '#00ff00',
  '#ffff00',
  '#ff00ff',
  '#00ffff',
  '#111111',
  '#010101',
  '#333333',
  '#808080',
  '#c0c0c0',
  '#fefefe',
  '#39ff14',
  '#00001a',
  '#1a0000',
  '#fffde7',
  '#abc',
];

const SURFACES: Record<AccentTheme, string[]> = {
  dark: ['#0d0d0d', '#1a1a1a'],
  light: ['#f2f2f2', '#ffffff'],
};

const mix = (top: string, share: number, under: string) => {
  const part = (hex: string, i: number) => parseInt(hex.slice(1 + i, 3 + i), 16);
  return `#${[0, 2, 4]
    .map((i) =>
      Math.round(part(top, i) * share + part(under, i) * (1 - share))
        .toString(16)
        .padStart(2, '0'),
    )
    .join('')}`;
};

function assertReadable(name: string, color: string) {
  for (const theme of ['dark', 'light'] as const) {
    const tokens = accentTokens(color, theme);
    assert.ok(tokens, `${name} ${color} gives tokens`);
    for (const surface of SURFACES[theme]) {
      const plain = contrastRatio(tokens.primary, surface);
      assert.ok(plain >= 4.5, `${name} ${color} as text on ${theme} ${surface}: ${plain.toFixed(2)}`);
      const tinted = contrastRatio(tokens.primary, mix(tokens.primary, 0.15, surface));
      assert.ok(tinted >= 4.5, `${name} ${color} as text on its own tint over ${surface}: ${tinted.toFixed(2)}`);
    }
    const onFill = contrastRatio(tokens.foreground, tokens.primary);
    assert.ok(onFill >= 4.5, `${name} ${color} carries text on ${theme}: ${onFill.toFixed(2)}`);
    const under = theme === 'dark' ? '#0d0d0d' : '#ffffff';
    const onButton = contrastRatio(tokens.foreground, mix(tokens.primary, 0.8, under));
    assert.ok(onButton >= 4.5, `${name} ${color} carries text as a kit button on ${theme}: ${onButton.toFixed(2)}`);
  }
}

test('every NHL club colour reads as text and carries text on both themes', () => {
  assert.equal(Object.keys(NHL_CLUBS).length, 32);
  for (const [club, color] of Object.entries(NHL_CLUBS)) assertReadable(club, color);
});

test('hostile colours are lifted or held back until they read', () => {
  for (const color of HOSTILE) assertReadable('hostile', color);
});

test('every hue at every lightness reads', () => {
  for (let r = 0; r <= 255; r += 51) {
    for (let g = 0; g <= 255; g += 51) {
      for (let b = 0; b <= 255; b += 51) {
        const hex = `#${[r, g, b].map((c) => c.toString(16).padStart(2, '0')).join('')}`;
        assertReadable('grid', hex);
      }
    }
  }
});

test('a colour that already reads is left as chosen', () => {
  assert.equal(accentTokens('#F47A38', 'dark')?.primary, '#f47a38');
  assert.equal(accentTokens('#39FF14', 'dark')?.primary, '#39ff14');
  assert.equal(accentTokens('#FFB81C', 'dark')?.primary, '#ffb81c');
});

test('a dark colour keeps its hue when lifted', () => {
  const navy = accentTokens('#00205B', 'dark');
  assert.ok(navy);
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(navy.primary.slice(i, i + 2), 16));
  assert.ok(b > r && b > g, `${navy.primary} is still blue`);
  const black = accentTokens('#000000', 'dark');
  assert.ok(black);
  assert.equal(new Set([1, 3, 5].map((i) => black.primary.slice(i, i + 2))).size, 1, `${black.primary} stays neutral`);
});

test('white is held back from pure white on the dark theme', () => {
  const white = accentTokens('#ffffff', 'dark');
  assert.ok(white);
  assert.notEqual(white.primary, '#ffffff');
  assert.equal(white.foreground, '#141414');
});

test('anything that is not a hex colour gives no accent', () => {
  for (const value of [
    '',
    'red',
    '#12',
    '#12345',
    '#1234567',
    'rgb(1,2,3)',
    '#ggg',
    'url(x)',
    '#fff; color: red',
    null,
    undefined,
  ]) {
    assert.equal(parseAccent(value), null);
    assert.equal(accentTokens(value), null);
    assert.equal(accentStyle(value), null);
  }
});

test('the style names both themes and nothing else', () => {
  assert.match(
    accentStyle('#CE1126') ?? '',
    /^--channel-accent-dark: #[0-9a-f]{6}; --channel-accent-on-dark: #[0-9a-f]{6}; --channel-accent-light: #[0-9a-f]{6}; --channel-accent-on-light: #[0-9a-f]{6}$/,
  );
});
