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
