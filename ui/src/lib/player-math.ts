/**
 * The arithmetic behind the video controls, kept free of the page so it can be tested on its own
 * (`npm test`).
 */

/**
 * A volume slider position (0 to 1) to the amplitude given to the player. Ears hear loudness on a
 * logarithmic scale (20·log10 of the amplitude, in decibels), so a straight slider would feel like it does
 * nothing in its upper half. The exact curve would make the lowest part of the slider silent, so the
 * amplitude follows the square of the position instead, a close and gentler fit: 80% on the slider is
 * 0.8 × 0.8 = 0.64 of the amplitude, and half the slider is a quarter of it (-12 dB). A cube, as VLC's own
 * slider has, drops to -18 dB at half and leaves the lower third of the slider nearly inaudible.
 */
export function levelToGain(level: number): number {
  const l = Math.min(1, Math.max(0, level));
  return l * l;
}

/** The slider position that gives `gain`, the inverse of `levelToGain`. */
export function gainToLevel(gain: number): number {
  return Math.sqrt(Math.min(1, Math.max(0, gain)));
}

/** Playback speeds the menu offers: five times slower to five times faster. */
export const SPEED_STEPS = [0.2, 0.25, 0.33, 0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4, 5] as const;
export const MIN_SPEED = SPEED_STEPS[0];
export const MAX_SPEED = SPEED_STEPS[SPEED_STEPS.length - 1];

/** The next faster (`dir` 1) or slower (-1) step; stays at the ends. */
export function stepSpeed(rate: number, dir: 1 | -1): number {
  if (dir === 1) return SPEED_STEPS.find((s) => s > rate + 1e-6) ?? MAX_SPEED;
  return [...SPEED_STEPS].reverse().find((s) => s < rate - 1e-6) ?? MIN_SPEED;
}

/** The speeds a click on the speed button goes through, the ones used most. */
export const CYCLE_SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 2] as const;

/** The next speed of the cycle after `rate`; after the last one it goes back to the slowest. */
export function cycleSpeed(rate: number): number {
  return CYCLE_SPEEDS.find((s) => s > rate + 1e-6) ?? CYCLE_SPEEDS[0];
}

/** A speed as text: 1.5x, 2x, 0.33x. */
export function formatRate(rate: number): string {
  return `${Number(rate.toFixed(2))}x`;
}

/** The two marks of a repeated section; either can be missing. */
export interface Section {
  a: number | null;
  b: number | null;
}

/**
 * The time to jump back to when playback has reached the end of the section, or null when it has not.
 * A section needs both marks, in order.
 */
export function loopTarget(time: number, { a, b }: Section): number | null {
  if (a === null || b === null || b <= a) return null;
  return time >= b ? a : null;
}

/**
 * Where playing backwards goes after moving `delta` seconds back from `now`. In reverse the end mark of the
 * section is where it starts and the start mark is where it ends: reaching the start repeats from the end mark.
 * A playhead that began before the section just runs down to the beginning. With no section, the beginning of
 * the video stops it, or repeats from the end when the whole video repeats.
 */
export function reverseStep(now: number, delta: number, section: Section, length: number, repeatAll: boolean): { time: number; stop: boolean } {
  const next = now - delta;
  const { a, b } = section;
  const inSection = a !== null && b !== null && b > a && now > a;
  const low = inSection ? a : 0;
  if (next > low) return { time: next, stop: false };
  if (inSection) return { time: b, stop: false };
  return repeatAll && length > 0 ? { time: length, stop: false } : { time: 0, stop: true };
}

/**
 * The section after the single section button is pressed at `time`. With nothing marked it sets the start; with
 * only the start it sets the end (a time before the start becomes the new start instead); with both it moves the
 * mark nearest to `time`, and a time outside the section moves the mark on that side.
 */
export function touchSection(section: Section, time: number): Section {
  const { a, b } = section;
  if (a === null) return { a: time, b: null };
  if (b === null) return time > a ? { a, b: time } : { a: time, b: null };
  if (time <= a) return { a: time, b };
  if (time >= b) return { a, b: time };
  return time - a < b - time ? { a: time, b } : { a, b: time };
}

/** Marks the start at `time`; an end that is no longer after it is dropped. */
export function markStart(section: Section, time: number): Section {
  return { a: time, b: section.b !== null && section.b <= time ? null : section.b };
}

/** Marks the end at `time`. Without a start the section begins at the start of the video. */
export function markEnd(section: Section, time: number): Section {
  if (time <= 0) return section;
  const a = section.a === null || time <= section.a ? 0 : section.a;
  return { a, b: time };
}

/** The least a section may last, so its marks cannot be dragged onto each other. */
export const MIN_SECTION = 0.1;

/** `section` with one mark moved to `time`, kept inside the video and apart from the other mark. */
export function moveEdge(section: Section, edge: 'a' | 'b', time: number, duration: number): Section {
  const { a, b } = section;
  if (edge === 'a') {
    const top = b === null ? duration : b - MIN_SECTION;
    return { a: Math.max(0, Math.min(top, time)), b };
  }
  const low = a === null ? 0 : a + MIN_SECTION;
  return { a, b: Math.min(duration, Math.max(low, time)) };
}

/** True when both marks are set, in order. */
export function isSection({ a, b }: Section): boolean {
  return a !== null && b !== null && b > a;
}

/** A jump to `time` while the player is confined to its section: refused (null) when it lands outside. */
export function confineJump(section: Section, time: number): number | null {
  if (!isSection(section)) return time;
  return time >= (section.a as number) && time <= (section.b as number) ? time : null;
}

/** A step to `time` while confined: kept at the nearest end of the section instead of leaving it. */
export function confineStep(section: Section, time: number): number {
  if (!isSection(section)) return time;
  return Math.min(section.b as number, Math.max(section.a as number, time));
}

/** Keeps a time inside the video. */
/**
 * Reads a time typed by the user: "83" (seconds), "1:23", "1:02:03", with decimals on the last part ("1:23.5").
 * Returns the seconds, or null when it is not a time.
 */
export function parseTime(text: string): number | null {
  const parts = text.trim().replace(',', '.').split(':');
  if (parts.length > 3 || parts.some((p) => p.trim() === '')) return null;
  let total = 0;
  for (let i = 0; i < parts.length; i++) {
    const last = i === parts.length - 1;
    // Only the last part may carry decimals; the others are whole numbers, and minutes and seconds stay under 60
    // when there is a larger unit in front of them.
    if (!(last ? /^\d+(\.\d+)?$/ : /^\d+$/).test(parts[i])) return null;
    const value = Number(parts[i]);
    if (i > 0 && value >= 60) return null;
    total = total * 60 + value;
  }
  return Number.isFinite(total) ? total : null;
}

export function clampTime(time: number, duration: number): number {
  const top = Number.isFinite(duration) ? duration : Math.max(0, time);
  return Math.min(top, Math.max(0, time));
}

const FALLBACK_FRAME = 1 / 30;

/**
 * How long one frame lasts, from the gaps between the media times of frames the player showed. The middle
 * value is used so a dropped frame (a double gap) does not skew it. Without usable samples: 30 frames a second.
 */
export function frameLength(gaps: number[]): number {
  const usable = gaps.filter((g) => g > 1 / 244 && g < 0.2).sort((x, y) => x - y);
  if (usable.length < 3) return FALLBACK_FRAME;
  return usable[Math.floor(usable.length / 2)];
}

/**
 * Where to seek to show the frame after (`dir` 1) or before (-1) the one at `time`. The target is the middle of
 * that frame, because seeking to its exact start can land on the frame before it by a rounding error.
 */
export function frameStepTarget(time: number, frame: number, dir: 1 | -1, duration: number): number {
  const current = Math.floor(time / frame + 1e-3);
  return clampTime((current + dir) * frame + frame / 2, duration);
}
