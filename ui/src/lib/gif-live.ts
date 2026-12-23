/**
 * Which GIF thumbnails may move. A grid can hold dozens of them, and each one decodes and repaints on its own, so
 * only a few move at a time: the ones that asked first, and when one scrolls away or closes, the next in line starts.
 * The pictures that wait show their still thumbnail (the first frame) with the same ".gif" tag.
 */

/** How many thumbnails move at once. */
export const MAX_LIVE = 6;

/** A GIF bigger than this stays still in the grid: loading it just for a thumbnail is not worth it. */
export const MAX_LIVE_BYTES = 8 * 1024 * 1024;

const live = new Set<string>();
const waiting: { id: string; grant: () => void }[] = [];

/** Asks to move. `grant` runs now if there is room, or later when there is. Returns the function that gives the place back. */
export function requestLive(id: string, grant: () => void): () => void {
  if (live.size < MAX_LIVE) {
    live.add(id);
    grant();
  } else {
    waiting.push({ id, grant });
  }
  return () => {
    const queued = waiting.findIndex((w) => w.id === id);
    if (queued >= 0) waiting.splice(queued, 1);
    if (!live.delete(id)) return;
    const next = waiting.shift();
    if (next) {
      live.add(next.id);
      next.grant();
    }
  };
}
