/**
 * A channel's accent: one chosen colour turned into the primary token pair
 * (`--color-primary`, `--color-primary-foreground`) for the block that wears
 * it. The chosen colour is kept as stored; what is drawn is that hue with its
 * lightness and chroma moved in OKLCH until it reads as text on the theme's
 * surfaces and carries text when used as a fill.
 */

export type AccentTheme = 'dark' | 'light';
export type AccentTokens = { primary: string; foreground: string };

type Rgb = [number, number, number];
type Oklch = { l: number; c: number; h: number };

export const ACCENT_CLASS = 'channel-accent';
export const MIN_CONTRAST = 4.5;

/** How strongly the accent tints a surface behind accent-coloured text (`bg-primary/15`). */
const SOFT_FILL = 0.15;
const MAX_CHROMA = 0.3;
const GREY_BELOW = 0.004;
const STEP = 0.004;

/** The weakest fill that carries text in the accent: the kit button is `bg-primary/80`. */
const WEAKEST_FILL = 0.8;

type ThemeRange = {
  /** Where accent text is hardest to read: the lightest surface of the dark theme, the darkest of the light one. */
  surface: Rgb;
  /** What shows through a translucent accent fill at its worst for the text on it. */
  under: Rgb;
  from: number;
  to: number;
  inks: Rgb[];
};

const THEMES: Record<AccentTheme, ThemeRange> = {
  dark: {
    surface: [26, 26, 26],
    under: [13, 13, 13],
    from: 0.3,
    to: 0.88,
    inks: [
      [20, 20, 20],
      [250, 250, 250],
    ],
  },
  light: {
    surface: [242, 242, 242],
    under: [255, 255, 255],
    from: 0.7,
    to: 0.2,
    inks: [
      [250, 250, 250],
      [20, 20, 20],
    ],
  },
};

export function parseAccent(value: string | null | undefined): string | null {
  const color = value?.trim() ?? '';
  if (!/^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i.test(color)) return null;
  const hex = color.slice(1).toLowerCase();
  return `#${hex.length === 3 ? [...hex].map((c) => c + c).join('') : hex}`;
}

const rgbOf = (hex: string): Rgb => [0, 2, 4].map((i) => parseInt(hex.slice(1 + i, 3 + i), 16)) as Rgb;

const hexOf = (rgb: Rgb) => `#${rgb.map((c) => Math.round(c).toString(16).padStart(2, '0')).join('')}`;

const toLinear = (c: number) => {
  const v = c / 255;
  return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
};

const fromLinear = (v: number) => 255 * (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055);

function oklchOf(rgb: Rgb): Oklch {
  const [r, g, b] = rgb.map(toLinear);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return {
    l: 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    c: Math.hypot(a, bb),
    h: Math.atan2(bb, a),
  };
}

function linearOf({ l, c, h }: Oklch): Rgb {
  const a = c * Math.cos(h);
  const b = c * Math.sin(h);
  const l3 = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m3 = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s3 = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
    -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
    -0.0041960863 * l3 - 0.7034186147 * m3 + 1.707614701 * s3,
  ];
}

const inGamut = (rgb: Rgb) => rgb.every((v) => v >= -0.0005 && v <= 1.0005);

/** The most chroma sRGB can show at this lightness and hue. */
function chromaLimit(l: number, h: number): number {
  let low = 0;
  let high = 0.4;
  for (let i = 0; i < 20; i++) {
    const mid = (low + high) / 2;
    if (inGamut(linearOf({ l, c: mid, h }))) low = mid;
    else high = mid;
  }
  return low;
}

/**
 * The hue at lightness `l`, as saturated for that lightness as the chosen
 * colour was for its own, so a lifted navy stays a strong blue and a grey
 * stays grey.
 */
function shade(chosen: Oklch, saturation: number, l: number): Rgb {
  const c = Math.min(saturation * chromaLimit(l, chosen.h), MAX_CHROMA);
  return linearOf({ l, c, h: chosen.h }).map((v) => Math.round(fromLinear(Math.min(1, Math.max(0, v))))) as Rgb;
}

const luminance = (rgb: Rgb) => {
  const [r, g, b] = rgb.map(toLinear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};

function contrast(a: Rgb, b: Rgb) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const over = (top: Rgb, share: number, under: Rgb) =>
  top.map((c, i) => Math.round(c * share + under[i] * (1 - share))) as Rgb;

/** The WCAG contrast ratio between two `#rrggbb` colours. */
export function contrastRatio(a: string, b: string): number {
  return contrast(rgbOf(a), rgbOf(b));
}

/**
 * The primary colour and the text colour to put on it for `color` on `theme`,
 * or null when `color` is not `#rgb` or `#rrggbb`. The primary meets 4.5:1 as
 * text on the theme's surface, plain and tinted with itself, and the
 * foreground meets 4.5:1 on the primary as a solid fill and as the kit
 * button's translucent one.
 */
export function accentTokens(color: string | null | undefined, theme: AccentTheme = 'dark'): AccentTokens | null {
  const hex = parseAccent(color);
  if (!hex) return null;
  const { surface, under, from, to, inks } = THEMES[theme];
  const chosenRgb = rgbOf(hex);
  const chosen = oklchOf(chosenRgb);
  const saturation =
    chosen.c < GREY_BELOW ? 0 : Math.min(1, chosen.c / Math.max(chromaLimit(chosen.l, chosen.h), GREY_BELOW));
  const toward = Math.sign(to - from);
  const inkOn = (fill: Rgb) =>
    inks.find(
      (ink) => contrast(ink, fill) >= MIN_CONTRAST && contrast(ink, over(fill, WEAKEST_FILL, under)) >= MIN_CONTRAST,
    );
  const reads = (rgb: Rgb) =>
    contrast(rgb, surface) >= MIN_CONTRAST &&
    contrast(rgb, over(rgb, SOFT_FILL, surface)) >= MIN_CONTRAST &&
    !!inkOn(rgb);

  // Very pale on dark, or very dark on light, is held at the far end of the range.
  let l = toward > 0 ? Math.min(Math.max(chosen.l, from), to) : Math.max(Math.min(chosen.l, from), to);
  let primary = l === chosen.l && chosen.c <= MAX_CHROMA ? chosenRgb : shade(chosen, saturation, l);
  while (!reads(primary) && (to - l) * toward > 0) {
    l += STEP * toward;
    primary = shade(chosen, saturation, l);
  }
  if (!reads(primary)) primary = shade(chosen, 0, to);

  const foreground = inkOn(primary) ?? inks[0];
  return { primary: hexOf(primary), foreground: hexOf(foreground) };
}

/**
 * The accent as CSS variables for both themes, for the `style` of an element
 * that also carries `ACCENT_CLASS`; null when `color` is not a colour.
 */
export function accentStyle(color: string | null | undefined): string | null {
  const dark = accentTokens(color, 'dark');
  const light = accentTokens(color, 'light');
  if (!dark || !light) return null;
  return [
    `--channel-accent-dark: ${dark.primary}`,
    `--channel-accent-on-dark: ${dark.foreground}`,
    `--channel-accent-light: ${light.primary}`,
    `--channel-accent-on-light: ${light.foreground}`,
  ].join('; ');
}
