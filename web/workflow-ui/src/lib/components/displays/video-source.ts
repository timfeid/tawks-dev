function hubFilePath(src: string): string | null {
  try {
    const path = new URL(src).pathname;
    return path.startsWith('/attachments/videos/') ? path : null;
  } catch {
    return null;
  }
}

/** A hub's own video: an HLS playlist the API serves under `/attachments/`, where the
 * viewer's attachment cookie or pass proves who they are. */
export function isHubVideo(src: string): boolean {
  return hubFilePath(src)?.endsWith('.m3u8') ?? false;
}

/** Only the API's own addresses get the cookie; the CDN answers signed links to anyone. */
export function sameOrigin(url: string, base: string): boolean {
  try {
    return new URL(url, base).origin === new URL(base).origin;
  } catch {
    return false;
  }
}

/** Captions read as text, so a track can show them from the page's own origin. */
export async function readCaptions(src: string): Promise<string | null> {
  try {
    const response = await fetch(src, { credentials: hubFilePath(src) ? 'include' : 'same-origin' });
    if (!response.ok) return null;
    const text = await response.text();
    return text.startsWith('WEBVTT') ? text : null;
  } catch {
    return null;
  }
}

export type Chapter = { title: string; start: number };

export function chaptersFrom(value: unknown): Chapter[] {
  if (!Array.isArray(value)) return [];
  return value
    .filter(
      (c): c is Chapter =>
        !!c && typeof c.title === 'string' && c.title.trim() !== '' && typeof c.start === 'number' && Number.isFinite(c.start) && c.start >= 0,
    )
    .map((c) => ({ title: c.title, start: c.start }))
    .sort((a, b) => a.start - b.start);
}

export function chapterAt(chapters: Chapter[], seconds: number): Chapter | undefined {
  let found: Chapter | undefined;
  for (const chapter of chapters) {
    if (chapter.start <= seconds + 0.25) found = chapter;
    else break;
  }
  return found;
}

export function clock(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  const h = Math.floor(whole / 3600);
  const m = Math.floor((whole % 3600) / 60);
  const s = String(whole % 60).padStart(2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}
