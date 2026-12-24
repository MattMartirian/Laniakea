/**
 * The equalizer of one video or song: what it holds, how it becomes audio filters, and the curve it draws. Pure
 * maths with no DOM, so it can be tested. Each file keeps its own settings; the three modes keep their own values
 * side by side, so switching mode (or band) loses nothing.
 */
import type { FilterSpec } from './audio-graph';

export type EqMode = 'simple' | 'advanced' | 'pro';
export type BandType = 'peaking' | 'lowshelf' | 'highshelf' | 'lowpass' | 'highpass' | 'notch';

export const BAND_TYPES: readonly BandType[] = ['peaking', 'lowshelf', 'highshelf', 'lowpass', 'highpass', 'notch'];
export const MAX_PRO_BANDS = 12;
export const GAIN_LIMIT = 18;
export const MIN_HZ = 20;
export const MAX_HZ = 20000;

/** A band of the pro mode, chosen freely. */
export interface ProBand {
  type: BandType;
  freq: number;
  gain: number;
  q: number;
  on: boolean;
}

export interface EqSettings {
  /** False plays the file flat while keeping every value. */
  enabled: boolean;
  mode: EqMode;
  /** Bass, mids and highs in dB. */
  simple: [number, number, number];
  /** The six bands of ADVANCED_BANDS, in dB. */
  advanced: [number, number, number, number, number, number];
  pro: ProBand[];
}

/** The six bands of the advanced mode, like a streaming player's: low shelf, four peaks, high shelf. */
export const ADVANCED_BANDS: readonly { freq: number; type: BandType }[] = [
  { freq: 60, type: 'lowshelf' },
  { freq: 150, type: 'peaking' },
  { freq: 400, type: 'peaking' },
  { freq: 1000, type: 'peaking' },
  { freq: 2400, type: 'peaking' },
  { freq: 15000, type: 'highshelf' },
];

export function defaultEq(): EqSettings {
  return { enabled: true, mode: 'simple', simple: [0, 0, 0], advanced: [0, 0, 0, 0, 0, 0], pro: [newBand(1000)] };
}

export function newBand(freq: number): ProBand {
  return { type: 'peaking', freq, gain: 0, q: 1, on: true };
}

const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, Number.isFinite(v) ? v : 0));

/** Settings brought inside their limits: what the service accepts, so a hand-edited or old value never breaks. */
export function sanitizeEq(raw: Partial<EqSettings> | null | undefined): EqSettings {
  const base = defaultEq();
  if (!raw) return base;
  const gains = (list: readonly number[] | undefined, size: number): number[] =>
    Array.from({ length: size }, (_, i) => clamp(list?.[i] ?? 0, -GAIN_LIMIT, GAIN_LIMIT));
  const pro = (raw.pro ?? base.pro).slice(0, MAX_PRO_BANDS).map(
    (b): ProBand => ({
      type: BAND_TYPES.includes(b.type) ? b.type : 'peaking',
      freq: clamp(b.freq, MIN_HZ, MAX_HZ),
      gain: clamp(b.gain, -GAIN_LIMIT, GAIN_LIMIT),
      q: clamp(b.q, 0.1, 18),
      on: b.on !== false,
    }),
  );
  return {
    enabled: raw.enabled !== false,
    mode: raw.mode === 'advanced' || raw.mode === 'pro' ? raw.mode : 'simple',
    simple: gains(raw.simple, 3) as EqSettings['simple'],
    advanced: gains(raw.advanced, 6) as EqSettings['advanced'],
    pro: pro.length > 0 ? pro : base.pro,
  };
}

/** The audio filters for these settings. Flat when it is off. The count only changes with the pro band list. */
export function filtersFor(eq: EqSettings): FilterSpec[] {
  if (!eq.enabled) return [];
  if (eq.mode === 'simple') {
    return [
      { type: 'lowshelf', freq: 120, gain: eq.simple[0], q: 0.707 },
      { type: 'peaking', freq: 1000, gain: eq.simple[1], q: 0.6 },
      { type: 'highshelf', freq: 6000, gain: eq.simple[2], q: 0.707 },
    ];
  }
  if (eq.mode === 'advanced') {
    return ADVANCED_BANDS.map((band, i) => ({ type: band.type, freq: band.freq, gain: eq.advanced[i] ?? 0, q: band.type === 'peaking' ? 1 : 0.707 }));
  }
  // A band that is off still takes its place in the chain (flat), so turning it on does not rebuild the chain.
  return eq.pro.map((b) => ({ type: b.type, freq: b.freq, gain: b.on ? b.gain : 0, q: b.q, ...(b.on ? {} : { off: true }) })).map(offToFlat);
}

function offToFlat(spec: FilterSpec & { off?: boolean }): FilterSpec {
  const { off, ...rest } = spec;
  if (!off) return rest;
  // Pass-through for every type: a peak or shelf with no gain, and a pass or notch filter pushed out of the way.
  if (rest.type === 'lowpass') return { ...rest, freq: MAX_HZ };
  if (rest.type === 'highpass') return { ...rest, freq: MIN_HZ };
  if (rest.type === 'notch') return { type: 'peaking', freq: rest.freq, gain: 0, q: 1 };
  return { ...rest, gain: 0 };
}

// --- the response curve: the magnitude of the biquad filters (RBJ audio EQ cookbook) ----------------------------------

interface Coeffs {
  b0: number;
  b1: number;
  b2: number;
  a1: number;
  a2: number;
}

function coefficients(spec: FilterSpec, sampleRate: number): Coeffs {
  const w0 = (2 * Math.PI * Math.min(spec.freq, sampleRate / 2 - 1)) / sampleRate;
  const cos = Math.cos(w0);
  const sin = Math.sin(w0);
  const A = 10 ** (spec.gain / 40);
  const q = Math.max(0.0001, spec.q);
  const alpha = sin / (2 * q);
  let b0: number, b1: number, b2: number, a0: number, a1: number, a2: number;
  switch (spec.type) {
    case 'peaking':
      [b0, b1, b2] = [1 + alpha * A, -2 * cos, 1 - alpha * A];
      [a0, a1, a2] = [1 + alpha / A, -2 * cos, 1 - alpha / A];
      break;
    case 'lowshelf': {
      const t = 2 * Math.sqrt(A) * alpha;
      [b0, b1, b2] = [A * (A + 1 - (A - 1) * cos + t), 2 * A * (A - 1 - (A + 1) * cos), A * (A + 1 - (A - 1) * cos - t)];
      [a0, a1, a2] = [A + 1 + (A - 1) * cos + t, -2 * (A - 1 + (A + 1) * cos), A + 1 + (A - 1) * cos - t];
      break;
    }
    case 'highshelf': {
      const t = 2 * Math.sqrt(A) * alpha;
      [b0, b1, b2] = [A * (A + 1 + (A - 1) * cos + t), -2 * A * (A - 1 + (A + 1) * cos), A * (A + 1 + (A - 1) * cos - t)];
      [a0, a1, a2] = [A + 1 - (A - 1) * cos + t, 2 * (A - 1 - (A + 1) * cos), A + 1 - (A - 1) * cos - t];
      break;
    }
    case 'lowpass':
      [b0, b1, b2] = [(1 - cos) / 2, 1 - cos, (1 - cos) / 2];
      [a0, a1, a2] = [1 + alpha, -2 * cos, 1 - alpha];
      break;
    case 'highpass':
      [b0, b1, b2] = [(1 + cos) / 2, -(1 + cos), (1 + cos) / 2];
      [a0, a1, a2] = [1 + alpha, -2 * cos, 1 - alpha];
      break;
    default:
      // notch
      [b0, b1, b2] = [1, -2 * cos, 1];
      [a0, a1, a2] = [1 + alpha, -2 * cos, 1 - alpha];
  }
  return { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 };
}

/** The gain of one filter at `freq`, in dB. */
export function responseAt(spec: FilterSpec, freq: number, sampleRate = 48000): number {
  const c = coefficients(spec, sampleRate);
  const w = (2 * Math.PI * freq) / sampleRate;
  const [cos1, sin1, cos2, sin2] = [Math.cos(w), Math.sin(w), Math.cos(2 * w), Math.sin(2 * w)];
  const nr = c.b0 + c.b1 * cos1 + c.b2 * cos2;
  const ni = -(c.b1 * sin1 + c.b2 * sin2);
  const dr = 1 + c.a1 * cos1 + c.a2 * cos2;
  const di = -(c.a1 * sin1 + c.a2 * sin2);
  const mag = Math.sqrt((nr * nr + ni * ni) / (dr * dr + di * di));
  return 20 * Math.log10(Math.max(mag, 1e-9));
}

/** The combined curve of all filters at `points` frequencies spread on a log scale from MIN_HZ to MAX_HZ, in dB. */
export function curve(specs: readonly FilterSpec[], points: number, sampleRate = 48000): number[] {
  return Array.from({ length: points }, (_, i) => {
    const freq = MIN_HZ * (MAX_HZ / MIN_HZ) ** (i / Math.max(1, points - 1));
    return specs.reduce((sum, s) => sum + responseAt(s, freq, sampleRate), 0);
  });
}

/** True when these filters leave the sound untouched, so nothing needs to be put in the audio path for them. */
export function isFlat(specs: readonly FilterSpec[]): boolean {
  return specs.every((s) => (s.type === 'peaking' || s.type === 'lowshelf' || s.type === 'highshelf') && s.gain === 0);
}

/** True when the settings are the untouched defaults, so there is nothing to keep for the file. */
export function isDefaultEq(eq: EqSettings): boolean {
  return JSON.stringify(eq) === JSON.stringify(defaultEq());
}

/** The most the settings lift any frequency, in dB (0 when they only cut or are flat). */
export function peakBoost(eq: EqSettings): number {
  return Math.max(0, ...curve(filtersFor(eq), 96));
}

/** Boosts beyond this can clip; the limiter catches them, but the user is told. */
export const HEADROOM_DB = 6;

// --- presets for the advanced bands ------------------------------------------------------------------------------------

export const PRESETS: readonly { id: string; gains: EqSettings['advanced'] }[] = [
  { id: 'flat', gains: [0, 0, 0, 0, 0, 0] },
  { id: 'bass', gains: [6, 4, 1, 0, 0, 0] },
  { id: 'treble', gains: [0, 0, 0, 1, 4, 6] },
  { id: 'vocal', gains: [-2, -1, 1, 4, 3, 0] },
  { id: 'rock', gains: [4, 2, -2, -1, 3, 4] },
  { id: 'electronic', gains: [5, 3, 0, -2, 2, 5] },
  { id: 'acoustic', gains: [3, 2, 1, 1, 2, 3] },
  { id: 'night', gains: [-3, -1, 1, 2, 0, -3] },
];

/** The preset whose gains match, or undefined when the bands were moved by hand. */
export function presetOf(gains: readonly number[]): string | undefined {
  return PRESETS.find((p) => p.gains.every((g, i) => g === gains[i]))?.id;
}
