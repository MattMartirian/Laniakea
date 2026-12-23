import { test } from 'node:test';
import assert from 'node:assert/strict';
import { histogram, scaleTop } from './histogram.ts';

test('every pixel is counted at its level, and transparent ones are not', () => {
  // Pure red, mid grey, white, and a fully transparent pixel.
  const h = histogram([255, 0, 0, 255, 128, 128, 128, 255, 255, 255, 255, 255, 10, 20, 30, 0]);
  assert.equal(h.count, 3);
  assert.equal(h.r[255], 2);
  assert.equal(h.r[128], 1);
  assert.equal(h.g[0], 1);
  assert.equal(h.luma[255], 1);
  assert.equal(h.luma[128], 1);
  assert.equal(h.luma[54], 1); // 0.2126 * 255
  assert.equal(h.r.reduce((a, b) => a + b, 0), 3);
});

test('a partial pixel at the end of the data is ignored', () => {
  assert.equal(histogram([1, 2, 3]).count, 0);
  assert.equal(histogram([]).count, 0);
});

test('the scale ignores the clipped ends unless they are all there is', () => {
  const clipped = histogram([...Array(50).fill([255, 255, 255, 255]).flat(), 100, 100, 100, 255]);
  assert.equal(scaleTop(clipped), 1);
  const only = histogram([255, 255, 255, 255, 255, 255, 255, 255]);
  assert.equal(scaleTop(only), 2);
});
