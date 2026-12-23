import assert from 'node:assert/strict';
import { test } from 'node:test';
import { buildTimeline, frameAt, frameHold, stepTime } from './gif-timeline.ts';

test('a frame that asks for 10 ms or less is held for 100 ms, like the browsers do', () => {
  assert.equal(frameHold(0), 100);
  assert.equal(frameHold(10), 100);
  assert.equal(frameHold(20), 20);
  assert.equal(frameHold(Number.NaN), 100);
});

test('the timeline adds up the hold of every frame', () => {
  const line = buildTimeline([100, 50, 200]);
  assert.deepEqual(line.starts, [0, 0.1, 0.15]);
  assert.equal(line.total, 0.35);
});

test('the frame on screen is the last one that has started, and the end stays on the last frame', () => {
  const line = buildTimeline([100, 50, 200]);
  assert.equal(frameAt(line, 0), 0);
  assert.equal(frameAt(line, 0.099), 0);
  assert.equal(frameAt(line, 0.1), 1);
  assert.equal(frameAt(line, 0.15), 2);
  assert.equal(frameAt(line, 0.34), 2);
  assert.equal(frameAt(line, 9), 2);
  assert.equal(frameAt(buildTimeline([]), 1), 0);
});

test('stepping goes one frame at a time and stops at both ends', () => {
  const line = buildTimeline([100, 50, 200]);
  assert.equal(stepTime(line, 0.12, 1), 0.15);
  assert.equal(stepTime(line, 0.12, -1), 0);
  assert.equal(stepTime(line, 0, -1), 0);
  assert.equal(stepTime(line, 0.3, 1), 0.15);
  // Every start time is its own frame: stepping through them visits each one.
  let time = 0;
  const seen = [frameAt(line, time)];
  for (let i = 0; i < 5; i++) {
    time = stepTime(line, time, 1);
    seen.push(frameAt(line, time));
  }
  assert.deepEqual(seen, [0, 1, 2, 2, 2, 2]);
});
