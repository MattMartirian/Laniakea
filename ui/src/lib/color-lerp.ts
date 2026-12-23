/**
 * Colour blending in OKLCH, for the fade between themes. Blending in RGB cuts a straight line through the middle
 * of the colour cube, which passes near grey, so two saturated colours meet in a dull mud. OKLCH keeps lightness,
 * chroma (purity) and hue as separate numbers: the hue travels the short way round the wheel while chroma and
 * lightness move in a line, so the colours in between stay clean. Pure maths with no DOM, so it can be tested.
 */

export interface Oklch {
  /** Lightness, 0 to 1. */
  l: number;
  /** Chroma (purity), 0 up to about 0.37 inside sRGB. */
  c: number;
  /** Hue in degrees, 0 to 360. Meaningless when chroma is about 0. */
  h: number;
}

/** Below this chroma a colour is grey and its hue says nothing. */
const GREY = 0.0004;

const toLinear = (v: number): number => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
const fromLinear = (v: number): number => (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055);

/** Parses #rrggbb. Returns null for anything else, so the caller can fall back to a plain switch. */
export function parseHex(hex: string): [number, number, number] | null {
  const m = /^#([0-9a-fA-F]{2})([0-9a-fA-F]{2})([0-9a-fA-F]{2})$/.exec(hex.trim());
  if (!m) return null;
  return [parseInt(m[1], 16) / 255, parseInt(m[2], 16) / 255, parseInt(m[3], 16) / 255];
}

export function hexToOklch(hex: string): Oklch | null {
  const rgb = parseHex(hex);
  if (!rgb) return null;
  const [r, g, b] = rgb.map(toLinear);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  const c = Math.hypot(A, B);
  const h = c < GREY ? 0 : ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360;
  return { l: L, c: c < GREY ? 0 : c, h };
}

/** Linear sRGB of an OKLCH colour; may fall outside 0..1 when the colour is outside the sRGB gamut. */
function linearRgb({ l, c, h }: Oklch): [number, number, number] {
  const a = c * Math.cos((h * Math.PI) / 180);
  const b = c * Math.sin((h * Math.PI) / 180);
  const l_ = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m_ = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s_ = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
    -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
    -0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_,
  ];
}

const inGamut = (rgb: number[]): boolean => rgb.every((v) => v >= -0.0005 && v <= 1.0005);

/** #rrggbb of an OKLCH colour. One outside sRGB loses chroma, keeping its lightness and hue, until it fits. */
export function oklchToHex(color: Oklch): string {
  const l = Math.min(1, Math.max(0, color.l));
  if (l <= 0) return '#000000';
  if (l >= 1) return '#ffffff';
  let c = Math.max(0, color.c);
  let rgb = linearRgb({ l, c, h: color.h });
  if (!inGamut(rgb)) {
    let lo = 0;
    let hi = c;
    for (let i = 0; i < 20; i++) {
      const mid = (lo + hi) / 2;
      if (inGamut(linearRgb({ l, c: mid, h: color.h }))) lo = mid;
      else hi = mid;
    }
    c = lo;
    rgb = linearRgb({ l, c, h: color.h });
  }
  return (
    '#' +
    rgb
      .map((v) => Math.round(Math.min(1, Math.max(0, fromLinear(Math.min(1, Math.max(0, v))))) * 255))
      .map((v) => v.toString(16).padStart(2, '0'))
      .join('')
  );
}

/**
 * The colour a fraction `t` of the way from `a` to `b` (0 gives `a`, 1 gives `b`). Hue takes the shorter way round.
 * A grey end has no hue, so the other end's hue is used and only the chroma grows or fades.
 */
export function lerpOklch(a: Oklch, b: Oklch, t: number): Oklch {
  let ha = a.h;
  let hb = b.h;
  if (a.c === 0 && b.c === 0) ha = hb = 0;
  else if (a.c === 0) ha = hb;
  else if (b.c === 0) hb = ha;
  let dh = hb - ha;
  if (dh > 180) dh -= 360;
  else if (dh < -180) dh += 360;
  return { l: a.l + (b.l - a.l) * t, c: a.c + (b.c - a.c) * t, h: (ha + dh * t + 360) % 360 };
}

/** Smooth start and end, so a fade does not lurch. */
export const easeInOut = (t: number): number => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);
