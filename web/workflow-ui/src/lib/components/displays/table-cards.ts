/** What a row gave for its picture, or nothing unless it is a whole https
 * address: the browser loads it, so nothing else is ever tried. */
export function pictureSrc(value: unknown): string {
  if (typeof value !== 'string') return '';
  const address = value.trim();
  return /^https:\/\/[^\s{}"'<>]+$/i.test(address) ? address : '';
}

/** The description kept beside a `{row.photo}` picture as `row.photo_alt`,
 * or nothing when the row has none. */
export function photoAlt(scope: Record<string, unknown>, photo: string | null | undefined): string {
  const key = photo?.trim().match(/^\{([\w.]+)\}$/)?.[1];
  if (!key) return '';
  let value: unknown = scope;
  for (const part of `${key}_alt`.split('.')) {
    value = value && typeof value === 'object' ? (value as Record<string, unknown>)[part] : undefined;
  }
  return typeof value === 'string' ? value.trim() : '';
}

/** What stands in for a missing picture: the first letters of the first and
 * last words of the title. */
export function cardInitials(title: string): string {
  const words = title
    .split(/\s+/)
    .map((word) => word.replace(/[^\p{L}\p{N}]/gu, ''))
    .filter(Boolean);
  if (!words.length) return '?';
  const first = Array.from(words[0])[0] ?? '';
  const last = words.length > 1 ? (Array.from(words[words.length - 1])[0] ?? '') : '';
  return (first + last).toUpperCase();
}

export type RowLink = { href: string; external: boolean };

/** Where a row's link goes, or nothing: a page inside Tawks opens in place,
 * an https address in a new tab, and nothing else is ever followed. */
export function rowLink(value: unknown): RowLink | null {
  if (typeof value !== 'string') return null;
  const target = value.trim();
  const slug = '[a-z0-9](?:[a-z0-9-]*[a-z0-9])?';
  if (new RegExp(`^/niche/${slug}/${slug}(?:/${slug}/${slug})?$`).test(target)) return { href: target, external: false };
  if (/^https:\/\/[^\s{}"'<>\\]+$/i.test(target)) return { href: target, external: true };
  return null;
}
