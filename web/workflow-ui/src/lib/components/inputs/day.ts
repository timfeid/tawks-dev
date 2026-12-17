const MAX_OFFSET_DAYS = 36_500;

const pad = (n: number, width: number) => String(n).padStart(width, '0');

/**
 * The day a date input's `min`, `max` or default names, as `YYYY-MM-DD`:
 * a day written that way, or `today`, `today+7` or `today-30` counted from the
 * viewer's own day. Anything else is no day.
 */
export function resolveDay(text: unknown, now: Date = new Date()): string | null {
  if (typeof text !== 'string') return null;
  const fixed = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(text.trim());
  if (fixed) {
    const [year, month, day] = [Number(fixed[1]), Number(fixed[2]), Number(fixed[3])];
    const at = new Date(Date.UTC(year, month - 1, day));
    at.setUTCFullYear(year);
    if (at.getUTCFullYear() !== year || at.getUTCMonth() !== month - 1 || at.getUTCDate() !== day) return null;
    return `${pad(year, 4)}-${pad(month, 2)}-${pad(day, 2)}`;
  }
  const counted = /^today(?:\s*([+-])\s*(\d+))?$/i.exec(text.trim());
  if (!counted) return null;
  const days = Number(counted[2] ?? 0);
  if (days > MAX_OFFSET_DAYS) return null;
  const at = new Date(now.getFullYear(), now.getMonth(), now.getDate() + (counted[1] === '-' ? -days : days));
  return `${pad(at.getFullYear(), 4)}-${pad(at.getMonth() + 1, 2)}-${pad(at.getDate(), 2)}`;
}
