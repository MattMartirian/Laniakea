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

/** Bar heights for the live view from a frequency snapshot (0 to 255 each): `count` bars spread evenly on a
 *  log scale over the lower four fifths of the bins, so the bass is not squeezed into one bar. */
export function liveBars(bins: ArrayLike<number>, count: number): number[] {
  const usable = Math.max(1, Math.floor(bins.length * 0.8));
  return Array.from({ length: count }, (_, i) => {
    const from = Math.floor(Math.pow(usable, i / count));
    const to = Math.max(from + 1, Math.floor(Math.pow(usable, (i + 1) / count)));
    let peak = 0;
    for (let k = from; k < Math.min(to, bins.length); k++) peak = Math.max(peak, bins[k] ?? 0);
    return peak;
  });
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

/** The lowest and highest sample in each of `slots` equal slices of a waveform: the true shape above and below zero. */
export function waveRanges(samples: ArrayLike<number>, slots: number): { min: number; max: number }[] {
  if (slots <= 0 || samples.length === 0) return [];
  return Array.from({ length: slots }, (_, i) => {
    const from = Math.floor((i * samples.length) / slots);
    const to = Math.max(from + 1, Math.floor(((i + 1) * samples.length) / slots));
    let min = Infinity;
    let max = -Infinity;
    for (let k = from; k < Math.min(to, samples.length); k++) {
      const s = samples[k] ?? 0;
      if (s < min) min = s;
      if (s > max) max = s;
    }
    return { min, max };
  });
}
