import assert from 'node:assert/strict';
import { test } from 'node:test';
import { SCOPE_SIZE, bandExcursions, fft } from './band-wave.ts';

const N = SCOPE_SIZE;
const signal = (f: (n: number) => number): Float32Array => Float32Array.from({ length: N }, (_, n) => f(n));
const near = (a: number, b: number, tol: number) => assert.ok(Math.abs(a - b) <= tol, `${a} is not within ${tol} of ${b}`);

test('the fft puts a tone of whole cycles into its own bin', () => {
  const re = Float32Array.from({ length: 64 }, (_, n) => Math.cos((2 * Math.PI * 5 * n) / 64));
  const im = new Float32Array(64);
  fft(re, im);
  near(re[5] as number, 32, 1e-3);
  near(re[3] as number, 0, 1e-3);
});

test('a steady tone gives equal crests in its band and nothing in the others', () => {
  const tone = signal((n) => 0.5 * Math.sin((2 * Math.PI * 40 * n) / N));
  const { up, down } = bandExcursions(tone, [[30, 50], [100, 140]]);
  near(up[0] as number, 0.5, 0.04);
  near(down[0] as number, 0.5, 0.04);
  assert.ok((up[1] as number) < 0.02 && (down[1] as number) < 0.02, 'a band with no sound stays flat');
});

test('an asymmetric signal gives crests of different size, as the real one has', () => {
  // sin(x) + 0.5 cos(2x) reaches 0.75 above zero and 1.5 below it.
  const wave = signal((n) => {
    const x = (2 * Math.PI * 20 * n) / N;
    return Math.sin(x) + 0.5 * Math.cos(2 * x);
  });
  const { up, down } = bandExcursions(wave, [[10, 60]]);
  near(up[0] as number, 0.75, 0.08);
  near(down[0] as number, 1.5, 0.1);
  assert.ok((down[0] as number) > (up[0] as number) * 1.6);
});

test('silence has no crests and only the last samples count', () => {
  const { up, down } = bandExcursions(new Float32Array(N * 2), [[5, 50]]);
  assert.deepEqual([up[0], down[0]], [0, 0]);
  const long = new Float32Array(N * 3);
  for (let n = 0; n < N; n++) long[N * 2 + n] = 0.4 * Math.sin((2 * Math.PI * 30 * n) / N);
  near(bandExcursions(long, [[25, 35]]).up[0] as number, 0.4, 0.04);
});
