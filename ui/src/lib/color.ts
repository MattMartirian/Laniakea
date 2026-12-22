/** Colour maths for the tag colour editor: `#rrggbb`, RGB and HSV, all integers or 0-1 floats as noted. */

export interface Rgb {
  r: number;
  g: number;
  b: number;
}
/** Hue 0-360, saturation and value 0-1. */
export interface Hsv {
  h: number;
  s: number;
  v: number;
}

const clamp = (n: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, n));

/** `#rrggbb` (the `#` is optional, `#rgb` is allowed) as RGB, or null if it is not a colour. */
export function parseHex(text: string): Rgb | null {
  let s = text.trim().replace(/^#/, '');
  if (/^[0-9a-f]{3}$/i.test(s)) s = [...s].map((c) => c + c).join('');
  if (!/^[0-9a-f]{6}$/i.test(s)) return null;
  const n = parseInt(s, 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
}

export function toHex({ r, g, b }: Rgb): string {
  const part = (n: number) => clamp(Math.round(n), 0, 255).toString(16).padStart(2, '0');
  return `#${part(r)}${part(g)}${part(b)}`;
}

export function rgbToHsv({ r, g, b }: Rgb): Hsv {
  const R = r / 255;
  const G = g / 255;
  const B = b / 255;
  const max = Math.max(R, G, B);
  const d = max - Math.min(R, G, B);
  let h = 0;
  if (d !== 0) {
    if (max === R) h = ((G - B) / d) % 6;
    else if (max === G) h = (B - R) / d + 2;
    else h = (R - G) / d + 4;
    h *= 60;
    if (h < 0) h += 360;
  }
  return { h, s: max === 0 ? 0 : d / max, v: max };
}

export function hsvToRgb({ h, s, v }: Hsv): Rgb {
  const c = v * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = v - c;
  const [r, g, b] =
    h < 60 ? [c, x, 0] : h < 120 ? [x, c, 0] : h < 180 ? [0, c, x] : h < 240 ? [0, x, c] : h < 300 ? [x, 0, c] : [c, 0, x];
  return { r: (r + m) * 255, g: (g + m) * 255, b: (b + m) * 255 };
}

/** A random pastel for a new tag: any hue, fixed saturation and lightness so text stays readable. */
export function randomPastel(): string {
  return toHex(hsvToRgb(hslToHsv(Math.random() * 360, 0.65, 0.78)));
}

function hslToHsv(h: number, s: number, l: number): Hsv {
  const v = l + s * Math.min(l, 1 - l);
  return { h, s: v === 0 ? 0 : 2 * (1 - l / v), v };
}

/** Inline style that gives a pill the colour of its tag: tinted background, stronger border. */
export function tint(color: string | null | undefined): string | undefined {
  if (!color) return undefined;
  return `background: color-mix(in srgb, ${color} 24%, var(--surface-2)); border-color: color-mix(in srgb, ${color} 60%, transparent)`;
}

/** Black or white, whichever reads better on this colour. */
export function readableOn(hex: string): string {
  const rgb = parseHex(hex);
  if (!rgb) return 'inherit';
  const lum = (0.299 * rgb.r + 0.587 * rgb.g + 0.114 * rgb.b) / 255;
  return lum > 0.6 ? '#111' : '#fff';
}
