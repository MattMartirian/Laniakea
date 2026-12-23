import assert from 'node:assert/strict';
import { test } from 'node:test';
import { downsample, liveBars, pseudoPeaks, shareAt } from './audio-visual.ts';

test('downsampling keeps the loudest of each slice and the right count', () => {
  assert.deepEqual(downsample([1, 9, 2, 3, 8, 4], 3), [9, 3, 8]);
  assert.deepEqual(downsample([5, 6], 4).length, 4);
  assert.deepEqual(downsample([], 4), []);
  assert.deepEqual(downsample([1, 2], 0), []);
});

test('the made-up waveform is steady for a key, differs between keys and stays in range', () => {
  assert.deepEqual(pseudoPeaks('a', 64), pseudoPeaks('a', 64));
  assert.notDeepEqual(pseudoPeaks('a', 64), pseudoPeaks('b', 64));
  assert.ok(pseudoPeaks('c', 200).every((v) => v >= 0 && v <= 255));
});

test('a pointer maps to a share of the width, clamped', () => {
  assert.equal(shareAt(50, 200), 0.25);
  assert.equal(shareAt(-5, 200), 0);
  assert.equal(shareAt(500, 200), 1);
  assert.equal(shareAt(10, 0), 0);
});

test('live bars give one bar per slot and the bass gets its own bars', () => {
  const bins = new Uint8Array(128);
  bins[1] = 200;
  const bars = liveBars(bins, 32);
  assert.equal(bars.length, 32);
  assert.ok((bars[0] ?? 0) === 200 || (bars[1] ?? 0) === 200 || (bars[2] ?? 0) === 200);
  assert.ok(bars.slice(16).every((v) => v === 0));
});
