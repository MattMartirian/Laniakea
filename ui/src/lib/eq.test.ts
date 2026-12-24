import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ADVANCED_BANDS, GAIN_LIMIT, MAX_PRO_BANDS, PRESETS, curve, defaultEq, filtersFor, isDefaultEq, isFlat, peakBoost, presetOf, responseAt, sanitizeEq } from './eq.ts';

const near = (a: number, b: number, tol = 0.15) => assert.ok(Math.abs(a - b) <= tol, `${a} is not within ${tol} of ${b}`);

test('a peak reaches its gain at its own frequency and leaves far away alone', () => {
  const peak = { type: 'peaking' as const, freq: 1000, gain: 6, q: 1 };
  near(responseAt(peak, 1000), 6);
  near(responseAt(peak, 30), 0, 0.3);
  near(responseAt(peak, 18000), 0, 0.6);
  near(responseAt({ ...peak, gain: -9 }, 1000), -9);
});

test('shelves reach their gain at their end of the spectrum and a flat band does nothing', () => {
  near(responseAt({ type: 'lowshelf', freq: 120, gain: 8, q: 0.707 }, 25), 8, 0.4);
  near(responseAt({ type: 'lowshelf', freq: 120, gain: 8, q: 0.707 }, 8000), 0, 0.3);
  near(responseAt({ type: 'highshelf', freq: 6000, gain: -6, q: 0.707 }, 19000), -6, 0.6);
  near(responseAt({ type: 'peaking', freq: 500, gain: 0, q: 2 }, 500), 0);
});

test('pass and notch filters cut where they should', () => {
  assert.ok(responseAt({ type: 'highpass', freq: 200, gain: 0, q: 0.707 }, 40) < -20);
  near(responseAt({ type: 'highpass', freq: 200, gain: 0, q: 0.707 }, 4000), 0, 0.2);
  assert.ok(responseAt({ type: 'lowpass', freq: 2000, gain: 0, q: 0.707 }, 12000) < -20);
  assert.ok(responseAt({ type: 'notch', freq: 1000, gain: 0, q: 5 }, 1000) < -40);
});

test('the curve of several filters adds up, and a flat equalizer is a flat line', () => {
  const flat = curve(filtersFor(defaultEq()), 32);
  assert.ok(flat.every((v) => Math.abs(v) < 0.01));
  const eq = { ...defaultEq(), simple: [6, 0, 6] as [number, number, number] };
  const c = curve(filtersFor(eq), 64);
  assert.ok(c[0] > 5 && c[63] > 5 && Math.abs(c[32]) < 3, 'bass and highs up, middle near flat');
});

test('each mode becomes the right filters, and off is flat', () => {
  const eq = defaultEq();
  assert.equal(filtersFor(eq).length, 3);
  assert.equal(filtersFor({ ...eq, mode: 'advanced' }).length, ADVANCED_BANDS.length);
  assert.deepEqual(filtersFor({ ...eq, enabled: false }), []);
  const pro = { ...eq, mode: 'pro' as const, pro: [{ type: 'peaking' as const, freq: 800, gain: 5, q: 2, on: true }, { type: 'highpass' as const, freq: 80, gain: 0, q: 0.7, on: false }] };
  const specs = filtersFor(pro);
  assert.equal(specs.length, 2, 'a band that is off keeps its place');
  assert.equal(specs[0].gain, 5);
  near(responseAt(specs[1], 40), 0, 0.5);
});

test('every mode keeps its own values when the mode changes', () => {
  const eq = { ...defaultEq(), simple: [3, 0, 0] as [number, number, number], advanced: [0, 0, 5, 0, 0, 0] as EqShape };
  const back = { ...eq, mode: 'advanced' as const };
  assert.deepEqual(back.simple, [3, 0, 0]);
  assert.equal(filtersFor(back)[2].gain, 5);
});
type EqShape = [number, number, number, number, number, number];

test('settings are brought inside their limits, and missing parts fall back to flat', () => {
  const clean = sanitizeEq({ mode: 'pro', simple: [99, -99, NaN], advanced: [1, 2], pro: Array.from({ length: 30 }, () => ({ type: 'bogus' as never, freq: 5, gain: 40, q: 0, on: true })) });
  assert.deepEqual(clean.simple, [GAIN_LIMIT, -GAIN_LIMIT, 0]);
  assert.deepEqual(clean.advanced, [1, 2, 0, 0, 0, 0]);
  assert.equal(clean.pro.length, MAX_PRO_BANDS);
  assert.deepEqual([clean.pro[0].type, clean.pro[0].freq, clean.pro[0].gain, clean.pro[0].q], ['peaking', 20, GAIN_LIMIT, 0.1]);
  assert.deepEqual(sanitizeEq(null), defaultEq());
  assert.equal(sanitizeEq({ mode: 'weird' as never }).mode, 'simple');
});

test('the boost warning measures the real peak of the curve, not just the largest slider', () => {
  assert.equal(peakBoost(defaultEq()), 0);
  const cut = { ...defaultEq(), simple: [-6, -6, -6] as [number, number, number] };
  assert.equal(peakBoost(cut), 0);
  const stacked = { ...defaultEq(), mode: 'advanced' as const, advanced: [0, 6, 6, 6, 0, 0] as EqShape };
  assert.ok(peakBoost(stacked) > 8, 'neighbouring bands add up beyond a single slider');
});

test('a preset is recognised until a band is moved', () => {
  assert.equal(presetOf(PRESETS[2].gains), 'treble');
  assert.equal(presetOf([1, 0, 0, 0, 0, 0]), undefined);
});

test('flat is recognised, so a file nobody equalized never gets an audio graph', () => {
  assert.ok(isFlat(filtersFor(defaultEq())));
  assert.ok(isFlat(filtersFor({ ...defaultEq(), enabled: false })));
  assert.ok(!isFlat(filtersFor({ ...defaultEq(), simple: [0, 2, 0] })));
  const pass = { ...defaultEq(), mode: 'pro' as const, pro: [{ type: 'highpass' as const, freq: 80, gain: 0, q: 0.7, on: true }] };
  assert.ok(!isFlat(filtersFor(pass)), 'a pass filter is not flat even with no gain');
  assert.ok(isDefaultEq(defaultEq()));
  assert.ok(!isDefaultEq({ ...defaultEq(), mode: 'pro' }));
});
