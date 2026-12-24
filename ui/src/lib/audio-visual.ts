/** The arithmetic of drawing a song: no canvas here, so it can be tested. */

/** `count` values from `values` (0 to 255), each the loudest of its slice, so a spike is never lost. */
export function downsample(values: readonly number[], count: number): number[] {
  if (count <= 0 || values.length === 0) return [];
  return Array.from({ length: count }, (_, i) => {
    const from = Math.floor((i * values.length) / count);
    const to = Math.max(from + 1, Math.floor(((i + 1) * values.length) / count));
    let peak = 0;
    for (let k = from; k < Math.min(to, values.length); k++) peak = Math.max(peak, values[k] ?? 0);
    return peak;
  });
}

/** A made-up waveform that is the same for the same key: for a song the worker could not decode, and for thumbnails. */
export function pseudoPeaks(key: string, count = 1024): number[] {
  let seed = 2166136261;
  for (let i = 0; i < key.length; i++) seed = Math.imul(seed ^ key.charCodeAt(i), 16777619) >>> 0;
  const next = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 0x1_0000_0000;
  };
  let level = 0.5;
  return Array.from({ length: count }, (_, i) => {
    level = Math.min(1, Math.max(0.1, level + (next() - 0.5) * 0.3));
    const swell = 0.65 + 0.35 * Math.sin((i / count) * Math.PI * (3 + (seed % 5)));
    return Math.round(Math.sqrt(level * swell) * 255);
  });
}

/** Where, as a share of the width, a pointer at `x` sits inside a box of `width`. Clamped to 0..1. */
export function shareAt(x: number, width: number): number {
  return width > 0 ? Math.min(1, Math.max(0, x / width)) : 0;
}

// --- axes of the spectrogram ----------------------------------------------------------------------------------------

const FREQUENCY_MARKS = [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000];

/** Where `hz` sits between `minHz` and `maxHz` on a log scale: 0 at the bottom, 1 at the top. */
export function freqPosition(hz: number, minHz: number, maxHz: number): number {
  if (!(hz > 0) || !(minHz > 0) || maxHz <= minHz) return 0;
  return Math.min(1, Math.max(0, Math.log(hz / minHz) / Math.log(maxHz / minHz)));
}

/** A frequency written the way audio tools do: 100, 1k, 2.5k, 10k. */
export function formatHz(hz: number): string {
  return hz >= 1000 ? `${Number((hz / 1000).toFixed(1))}k` : String(Math.round(hz));
}

/** The frequency marks that fall inside the range and are at least `minGap` (0 to 1 of the height) apart. */
export function frequencyTicks(minHz: number, maxHz: number, minGap = 0.07): { hz: number; at: number }[] {
  const ticks: { hz: number; at: number }[] = [];
  for (const hz of FREQUENCY_MARKS) {
    if (hz < minHz || hz > maxHz) continue;
    const at = freqPosition(hz, minHz, maxHz);
    const last = ticks[ticks.length - 1];
    if (!last || at - last.at >= minGap) ticks.push({ hz, at });
  }
  return ticks;
}

const TIME_STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600];

/** Marks along the time axis, in seconds, at a round step that keeps them at least `minPixels` apart. */
export function timeTicks(length: number, width: number, minPixels = 64): number[] {
  if (!(length > 0) || !(width > 0)) return [];
  const step = TIME_STEPS.find((s) => (s / length) * width >= minPixels) ?? TIME_STEPS[TIME_STEPS.length - 1];
  const ticks: number[] = [];
  for (let t = 0; t <= length; t += step) ticks.push(t);
  return ticks;
}

/** 83 seconds as 1:23, an hour and a bit as 1:02:03. */
export function formatClock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = String(s % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${sec}` : `${m}:${sec}`;
}

/** `count` colours along `stops` (each an [r, g, b] triple of 0 to 255), blended in a straight line between neighbours. */
export function colourRamp(stops: readonly (readonly [number, number, number])[], count: number): [number, number, number][] {
  if (stops.length === 0 || count <= 0) return [];
  if (stops.length === 1) return Array.from({ length: count }, () => [...stops[0]] as [number, number, number]);
  return Array.from({ length: count }, (_, i) => {
    const x = (i / Math.max(1, count - 1)) * (stops.length - 1);
    const k = Math.min(stops.length - 2, Math.floor(x));
    const f = x - k;
    const a = stops[k];
    const b = stops[k + 1];
    return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f] as [number, number, number];
  });
}

// --- the live views ---------------------------------------------------------------------------------------------------

/** The lowest and highest level the band view draws, in dB. */
export const BAND_FLOOR_DB = -90;
export const BAND_CEIL_DB = 0;

/** Where a level sits between the floor and the ceiling of the band view: 0 at the floor, 1 at the ceiling. */
export function dbShare(db: number, floor = BAND_FLOOR_DB, ceil = BAND_CEIL_DB): number {
  if (!Number.isFinite(db)) return 0;
  return Math.min(1, Math.max(0, (db - floor) / (ceil - floor)));
}

/**
 * For each of `count` bands spread on a log scale from `minHz` to `maxHz`, the first and last analyser bin it
 * covers (inclusive). A band narrower than a bin still gets the bin it falls in.
 */
export function bandBins(count: number, minHz: number, maxHz: number, sampleRate: number, binCount: number): [number, number][] {
  const hzPerBin = sampleRate / 2 / binCount;
  const top = Math.min(maxHz, sampleRate / 2);
  return Array.from({ length: count }, (_, i) => {
    const lo = minHz * (top / minHz) ** (i / count);
    const hi = minHz * (top / minHz) ** ((i + 1) / count);
    const first = Math.min(binCount - 1, Math.max(0, Math.floor(lo / hzPerBin)));
    const last = Math.min(binCount - 1, Math.max(first, Math.ceil(hi / hzPerBin) - 1));
    return [first, last];
  });
}

/** The strongest bin of each band, in dB. */
export function bandLevels(db: ArrayLike<number>, bins: readonly (readonly [number, number])[]): number[] {
  return bins.map(([first, last]) => {
    let peak = -Infinity;
    for (let k = first; k <= last && k < db.length; k++) peak = Math.max(peak, db[k] ?? -Infinity);
    return peak;
  });
}

/** Peak-hold caps: each cap jumps up to the level and then falls by `fall` per call, never below the level. */
export function holdPeaks(previous: readonly number[], levels: readonly number[], fall: number): number[] {
  return levels.map((level, i) => Math.max(level, (previous[i] ?? -Infinity) - fall));
}

// --- the real waveform -----------------------------------------------------------------------------------------------

/** Seconds of the song the close-up shows at once, with the playing moment in the middle. */
export const ZOOM_SECONDS = 10;

/**
 * The lowest and highest value, -1 to 1, of the part of a real waveform between two positions of the song (0 to
 * 1). `buckets` holds `[low, high, low, high, ...]` as -127 to 127. Null when the span is outside the song.
 */
export function waveRange(buckets: ArrayLike<number>, from: number, to: number): { low: number; high: number } | null {
  const count = Math.floor(buckets.length / 2);
  if (count === 0 || to <= 0 || from >= 1 || !(to > from)) return null;
  const first = Math.max(0, Math.min(count - 1, Math.floor(Math.max(0, from) * count)));
  const last = Math.max(first + 1, Math.min(count, Math.ceil(Math.min(1, to) * count)));
  let low = 0;
  let high = 0;
  for (let i = first; i < last; i++) {
    low = Math.min(low, (buckets[i * 2] ?? 0) / 127);
    high = Math.max(high, (buckets[i * 2 + 1] ?? 0) / 127);
  }
  return { low: Math.max(-1, low), high: Math.min(1, high) };
}

/** Where the close-up starts, in seconds: the moment playing is in the middle of the window. */
export function zoomStart(time: number): number {
  return time - ZOOM_SECONDS / 2;
}

/** The time after dragging the close-up by `dx` of its `width` pixels: the wave follows the pointer. */
export function scrubbedTime(startTime: number, dx: number, width: number, length: number): number {
  if (!(width > 0)) return startTime;
  return Math.min(Math.max(0, length), Math.max(0, startTime - (dx / width) * ZOOM_SECONDS));
}
