/**
 * The window's own settings (theme, view, shortcuts, menus) as one text, for a backup to carry. They live in
 * localStorage, one key each, and hold no library data.
 */
const PREFIX = 'laniakea.';
/** Switches for finding faults: they belong to this computer and to today. */
const LEFT_OUT = ['laniakea.thumbLog', 'laniakea.debugDrag'];

const ours = (key: string): boolean => key.startsWith(PREFIX) && !LEFT_OUT.includes(key);

export function saveWindowSettings(from: Storage = localStorage): string {
  const all: Record<string, string> = {};
  for (let i = 0; i < from.length; i++) {
    const key = from.key(i);
    if (key !== null && ours(key)) all[key] = from.getItem(key) ?? '';
  }
  return JSON.stringify(all);
}

/** Puts saved settings in the place of the current ones. The page has to be loaded again to follow them. */
export function restoreWindowSettings(text: string, to: Storage = localStorage): void {
  let saved: unknown;
  try {
    saved = JSON.parse(text);
  } catch {
    return;
  }
  if (typeof saved !== 'object' || saved === null || Array.isArray(saved)) return;
  const current = Array.from({ length: to.length }, (_, i) => to.key(i)).filter((key) => key !== null && ours(key));
  for (const key of current) to.removeItem(key as string);
  for (const [key, value] of Object.entries(saved)) if (ours(key) && typeof value === 'string') to.setItem(key, value);
}
