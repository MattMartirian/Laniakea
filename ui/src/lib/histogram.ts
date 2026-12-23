/** Counts how many pixels have each level of red, green, blue and brightness (0 to 255). */
export interface Histogram {
  r: number[];
  g: number[];
  b: number[];
  luma: number[];
  /** Pixels counted: transparent ones are not. */
  count: number;
}

const bins = (): number[] => new Array<number>(256).fill(0);

/** From RGBA bytes, as `getImageData` gives them. Pixels that are almost fully transparent are left out. */
export function histogram(rgba: ArrayLike<number>): Histogram {
  const h: Histogram = { r: bins(), g: bins(), b: bins(), luma: bins(), count: 0 };
  for (let i = 0; i + 3 < rgba.length; i += 4) {
    if (rgba[i + 3] < 8) continue;
    const r = rgba[i];
    const g = rgba[i + 1];
    const b = rgba[i + 2];
    h.r[r]++;
    h.g[g]++;
    h.b[b]++;
    // Rec. 709 weights, the usual for brightness.
    h.luma[Math.min(255, Math.round(0.2126 * r + 0.7152 * g + 0.0722 * b))]++;
    h.count++;
  }
  return h;
}

/**
 * The count the tallest bar stands for. The first and last level are left out of the scale when anything else
 * is there: a photo with a clipped sky has a huge spike at 255 that would flatten everything else.
 */
export function scaleTop(h: Histogram): number {
  let inner = 0;
  let all = 0;
  for (const channel of [h.r, h.g, h.b, h.luma]) {
    for (let i = 0; i < 256; i++) {
      all = Math.max(all, channel[i]);
      if (i > 0 && i < 255) inner = Math.max(inner, channel[i]);
    }
  }
  return inner > 0 ? inner : all;
}
