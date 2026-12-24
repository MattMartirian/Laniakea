import assert from 'node:assert/strict';
import { test } from 'node:test';
import { downsample, pseudoPeaks, shareAt } from './audio-visual.ts';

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

import { colourRamp, formatClock, formatHz, freqPosition, frequencyTicks, timeTicks } from './audio-visual.ts';

test('frequencies sit on a log axis and are written like audio tools write them', () => {
  assert.equal(freqPosition(20, 20, 20000), 0);
  assert.equal(freqPosition(20000, 20, 20000), 1);
  assert.ok(Math.abs(freqPosition(632.45, 20, 20000) - 0.5) < 0.001, 'the middle of a log axis is the geometric mean');
  assert.equal(freqPosition(5, 20, 20000), 0, 'below the range is clamped');
  assert.equal(formatHz(100), '100');
  assert.equal(formatHz(1000), '1k');
  assert.equal(formatHz(2500), '2.5k');
  assert.equal(formatHz(10000), '10k');
});

test('frequency marks stay inside the range and apart from each other', () => {
  const marks = frequencyTicks(20, 20000);
  assert.ok(marks.length >= 6 && marks.length <= 10);
  assert.ok(marks.every((m, i) => i === 0 || m.at - marks[i - 1].at >= 0.07));
  assert.deepEqual(frequencyTicks(20, 10804).map((m) => m.hz).filter((hz) => hz > 10000), [], 'a song with a lower top has no mark past it');
});

test('time marks use a round step and are never too close', () => {
  assert.deepEqual(timeTicks(30, 600).slice(0, 3), [0, 5, 10]);
  const ticks = timeTicks(240, 500);
  const step = ticks[1] - ticks[0];
  assert.ok((step / 240) * 500 >= 64);
  assert.deepEqual(timeTicks(0, 500), []);
  assert.equal(formatClock(83), '1:23');
  assert.equal(formatClock(3723), '1:02:03');
});

test('a colour ramp starts and ends on its first and last stops and blends between', () => {
  const ramp = colourRamp([[0, 0, 0], [100, 0, 0], [100, 200, 0]], 5);
  assert.deepEqual(ramp[0], [0, 0, 0]);
  assert.deepEqual(ramp[2], [100, 0, 0]);
  assert.deepEqual(ramp[4], [100, 200, 0]);
  assert.deepEqual(ramp[1], [50, 0, 0]);
  assert.deepEqual(colourRamp([], 3), []);
});

import { BAND_FLOOR_DB, bandBins, bandLevels, dbShare, holdPeaks } from './audio-visual.ts';

test('a level maps between the floor and the ceiling and never leaves them', () => {
  assert.equal(dbShare(0), 1);
  assert.equal(dbShare(BAND_FLOOR_DB), 0);
  assert.equal(dbShare(-45), 0.5);
  assert.equal(dbShare(-200), 0);
  assert.equal(dbShare(12), 1);
  assert.equal(dbShare(-Infinity), 0);
});

test('log bands cover the bins in order without gaps going backwards, and the bass is not squeezed', () => {
  const bins = bandBins(32, 20, 20000, 44100, 4096);
  assert.equal(bins.length, 32);
  assert.ok(bins.every(([a, b], i) => b >= a && (i === 0 || a >= bins[i - 1][0])));
  assert.ok(bins[31][1] <= 4095);
  // 1 kHz is bin 1000 / 5.38 = 186; the band holding it sits in the middle of the list, not near the start.
  const holding = bins.findIndex(([a, b]) => a <= 186 && b >= 186);
  assert.ok(holding > 12 && holding < 22, `band ${holding}`);
});

test('a band takes the strongest of its bins, and a cap falls slowly but jumps up at once', () => {
  assert.deepEqual(bandLevels([-80, -60, -30, -90], [[0, 1], [2, 3]]), [-60, -30]);
  assert.deepEqual(holdPeaks([-20, -50], [-40, -10], 3), [-23, -10]);
  assert.deepEqual(holdPeaks([], [-40], 3), [-40]);
});

import { ZOOM_SECONDS, scrubbedTime, waveRange, zoomStart } from './audio-visual.ts';

test('a span of the real waveform reports its own lowest and highest value, kept apart', () => {
  // Four buckets: low and high of each, as -127 to 127.
  const buckets = [-127, 64, -10, 20, -40, 127, 0, 0];
  const first = waveRange(buckets, 0, 0.25);
  assert.equal(first?.low, -1);
  assert.ok(Math.abs((first?.high ?? 0) - 64 / 127) < 1e-9);
  const spanning = waveRange(buckets, 0.2, 0.6);
  assert.equal(spanning?.low, -1, 'a span over several buckets keeps the lowest low');
  assert.equal(spanning?.high, 1, 'and the highest high');
  assert.equal(waveRange(buckets, 0.5, 0.75)?.high, 1);
});

test('outside the song or with no data there is nothing to draw', () => {
  const buckets = [-10, 10, -10, 10];
  assert.equal(waveRange(buckets, -0.5, -0.1), null);
  assert.equal(waveRange(buckets, 1, 1.4), null);
  assert.equal(waveRange([], 0, 1), null);
  assert.ok(waveRange(buckets, -0.2, 0.3), 'a span that overlaps the start still draws');
});

test('the close-up puts the playing moment in the middle and dragging it moves the wave with the pointer', () => {
  assert.equal(zoomStart(30), 30 - ZOOM_SECONDS / 2);
  // Dragging half the width to the right shows an earlier part: time goes back by half the window.
  assert.equal(scrubbedTime(30, 100, 200, 120), 30 - ZOOM_SECONDS / 2);
  assert.equal(scrubbedTime(30, -100, 200, 120), 30 + ZOOM_SECONDS / 2);
  assert.equal(scrubbedTime(2, 400, 200, 120), 0, 'never before the start');
  assert.equal(scrubbedTime(118, -400, 200, 120), 120, 'never past the end');
});
