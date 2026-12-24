/**
 * What each frequency band of a sound is doing right now, with its upward and downward excursion measured on
 * their own. The analyser only gives magnitudes, which cannot tell a crest above zero from one below it, so this
 * reads the last samples, takes their spectrum, and for each band rebuilds just that band's part of the signal at
 * a few hundred points in the middle of the window, where the Hann window is still strong. The highest and lowest
 * of those points are the band's two crests. A steady tone gives two equal crests; a kick or distorted sound
 * gives crests of different size, as the real signal does.
 */

/** In-place radix-2 FFT. The length must be a power of two. */
export function fft(re: Float32Array, im: Float32Array): void {
  const n = re.length;
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    for (; j & bit; bit >>= 1) j ^= bit;
    j ^= bit;
    if (i < j) {
      [re[i], re[j]] = [re[j] as number, re[i] as number];
      [im[i], im[j]] = [im[j] as number, im[i] as number];
    }
  }
  for (let len = 2; len <= n; len <<= 1) {
    const angle = (-2 * Math.PI) / len;
    const wr = Math.cos(angle);
    const wi = Math.sin(angle);
    for (let start = 0; start < n; start += len) {
      let cr = 1;
      let ci = 0;
      for (let k = 0; k < len / 2; k++) {
        const a = start + k;
        const b = a + len / 2;
        const tr = (re[b] as number) * cr - (im[b] as number) * ci;
        const ti = (re[b] as number) * ci + (im[b] as number) * cr;
        re[b] = (re[a] as number) - tr;
        im[b] = (im[a] as number) - ti;
        re[a] = (re[a] as number) + tr;
        im[a] = (im[a] as number) + ti;
        const next = cr * wr - ci * wi;
        ci = cr * wi + ci * wr;
        cr = next;
      }
    }
  }
}

export interface Excursions {
  /** The highest the band's signal goes above zero, per band; 0 when it never does. */
  up: number[];
  /** The lowest it goes below zero, as a positive number. */
  down: number[];
}

/** Window length of the measure: about 46 ms at 44.1 kHz, enough for a bass note to show. */
export const SCOPE_SIZE = 2048;

const tables = new Map<number, { cos: Float32Array; sin: Float32Array; hann: Float32Array }>();

function tablesFor(n: number): { cos: Float32Array; sin: Float32Array; hann: Float32Array } {
  let t = tables.get(n);
  if (!t) {
    t = {
      cos: Float32Array.from({ length: n }, (_, i) => Math.cos((2 * Math.PI * i) / n)),
      sin: Float32Array.from({ length: n }, (_, i) => Math.sin((2 * Math.PI * i) / n)),
      hann: Float32Array.from({ length: n }, (_, i) => 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / n)),
    };
    tables.set(n, t);
  }
  return t;
}

/**
 * The two crests of each band. `samples` are the last values of the signal (the final `size` are used, `size` a
 * power of two) and `bands` the first and last bin of each band (inclusive, bins of this `size`). `points` is how
 * many instants of the signal's middle half are measured.
 */
export function bandExcursions(samples: ArrayLike<number>, bands: readonly (readonly [number, number])[], size = SCOPE_SIZE, points = 384): Excursions {
  const { cos, sin, hann } = tablesFor(size);
  const re = new Float32Array(size);
  const im = new Float32Array(size);
  const offset = samples.length - size;
  for (let i = 0; i < size; i++) re[i] = (samples[offset + i] ?? 0) * (hann[i] as number);
  fft(re, im);
  const times = Array.from({ length: points }, (_, m) => size / 4 + Math.floor((m * size) / 2 / points));
  const up: number[] = [];
  const down: number[] = [];
  for (const [first, last] of bands) {
    let high = 0;
    let low = 0;
    for (const t of times) {
      let sum = 0;
      for (let k = Math.max(1, first); k <= last && k < size / 2; k++) {
        const at = (k * t) % size;
        sum += (re[k] as number) * (cos[at] as number) - (im[k] as number) * (sin[at] as number);
      }
      // Positive bins stand for half of the real signal: the other half is their mirror image, hence the 2.
      const value = ((2 / size) * sum) / Math.max(0.05, hann[t] as number);
      if (value > high) high = value;
      if (value < low) low = value;
    }
    up.push(high);
    down.push(Math.abs(low));
  }
  return { up, down };
}
