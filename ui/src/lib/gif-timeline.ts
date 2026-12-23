/**
 * The clock of an animated GIF. A GIF is a list of frames, each held for its own time, so "where are we" is a
 * lookup in the start time of every frame. Kept apart from the player so it can be tested without a browser.
 */

/** Browsers show a GIF frame that asks for 10 ms or less for 100 ms (some files carry 0): so does the player. */
export function frameHold(ms: number): number {
  return Number.isFinite(ms) && ms > 10 ? ms : 100;
}

export interface Timeline {
  /** When each frame starts, in seconds. */
  starts: number[];
  /** The whole animation, in seconds. */
  total: number;
}

export function buildTimeline(holdsMs: number[]): Timeline {
  const starts: number[] = [];
  let at = 0;
  for (const ms of holdsMs) {
    starts.push(at / 1000);
    at += frameHold(ms);
  }
  return { starts, total: at / 1000 };
}

/** The frame on screen at `time`: the last one that has started. A time past the end stays on the last frame. */
export function frameAt(timeline: Timeline, time: number): number {
  const { starts } = timeline;
  if (starts.length === 0) return 0;
  let lo = 0;
  let hi = starts.length - 1;
  // A hair of slack, so the start time of a frame (computed the same way) always lands on that frame.
  const t = time + 1e-9;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (starts[mid] <= t) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

/** The time to show the frame after (1) or before (-1) the one at `time`; stays put at either end. */
export function stepTime(timeline: Timeline, time: number, dir: 1 | -1): number {
  const at = frameAt(timeline, time);
  const next = Math.min(timeline.starts.length - 1, Math.max(0, at + dir));
  return timeline.starts[next] ?? 0;
}
