import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  MAX_SPEED,
  MIN_SPEED,
  clampTime,
  confineJump,
  confineStep,
  cycleSpeed,
  formatRate,
  frameLength,
  frameStepTarget,
  reverseStep,
  parseTime,
  gainToLevel,
  levelToGain,
  loopTarget,
  markEnd,
  markStart,
  moveEdge,
  touchSection,
  stepSpeed,
} from './player-math.ts';

const near = (a: number, b: number, eps = 1e-9) => assert.ok(Math.abs(a - b) < eps, `${a} is not near ${b}`);

test('the volume follows the square of the slider and both ends are exact', () => {
  assert.equal(levelToGain(0), 0);
  assert.equal(levelToGain(1), 1);
  near(levelToGain(0.5), 0.25);
  near(levelToGain(0.8), 0.64);
  assert.equal(levelToGain(-3), 0);
  assert.equal(levelToGain(7), 1);
});

test('a gain maps back to the slider position it came from', () => {
  for (const level of [0, 0.1, 0.25, 0.5, 0.8, 1]) near(gainToLevel(levelToGain(level)), level);
});

test('speed steps go from a fifth to five times and stop at the ends', () => {
  assert.equal(MIN_SPEED, 0.2);
  assert.equal(MAX_SPEED, 5);
  assert.equal(stepSpeed(1, 1), 1.25);
  assert.equal(stepSpeed(1, -1), 0.75);
  assert.equal(stepSpeed(5, 1), 5);
  assert.equal(stepSpeed(0.2, -1), 0.2);
  assert.equal(stepSpeed(1.1, 1), 1.25);
  assert.equal(stepSpeed(1.1, -1), 1);
});

test('speeds are written without trailing zeros', () => {
  assert.equal(formatRate(1), '1x');
  assert.equal(formatRate(1.5), '1.5x');
  assert.equal(formatRate(0.33), '0.33x');
});

test('a section only repeats with both marks in order, and jumps back at its end', () => {
  assert.equal(loopTarget(9, { a: null, b: 8 }), null);
  assert.equal(loopTarget(9, { a: 2, b: null }), null);
  assert.equal(loopTarget(9, { a: 8, b: 2 }), null);
  assert.equal(loopTarget(7.9, { a: 2, b: 8 }), null);
  assert.equal(loopTarget(8, { a: 2, b: 8 }), 2);
  assert.equal(loopTarget(8.4, { a: 2, b: 8 }), 2);
});

test('the section button sets the start, then the end, then moves the nearest mark', () => {
  let s = touchSection({ a: null, b: null }, 3);
  assert.deepEqual(s, { a: 3, b: null });
  s = touchSection(s, 9);
  assert.deepEqual(s, { a: 3, b: 9 });
  // Inside the section the nearer mark moves; outside it, the mark on that side does.
  assert.deepEqual(touchSection(s, 4), { a: 4, b: 9 });
  assert.deepEqual(touchSection(s, 8), { a: 3, b: 8 });
  assert.deepEqual(touchSection(s, 1), { a: 1, b: 9 });
  assert.deepEqual(touchSection(s, 12), { a: 3, b: 12 });
  // A second press before the start moves the start instead of making an empty section.
  assert.deepEqual(touchSection({ a: 5, b: null }, 2), { a: 2, b: null });
});

test('marking the start or the end keeps the section valid', () => {
  assert.deepEqual(markStart({ a: 1, b: 5 }, 3), { a: 3, b: 5 });
  assert.deepEqual(markStart({ a: 1, b: 5 }, 6), { a: 6, b: null });
  assert.deepEqual(markEnd({ a: null, b: null }, 4), { a: 0, b: 4 });
  assert.deepEqual(markEnd({ a: 2, b: null }, 4), { a: 2, b: 4 });
  assert.deepEqual(markEnd({ a: 5, b: null }, 4), { a: 0, b: 4 });
  assert.deepEqual(markEnd({ a: 2, b: 9 }, 0), { a: 2, b: 9 });
});

test('times stay inside the video', () => {
  assert.equal(clampTime(-1, 10), 0);
  assert.equal(clampTime(11, 10), 10);
  assert.equal(clampTime(4, 10), 4);
  assert.equal(clampTime(4, Infinity), 4);
});

test('the frame length is the middle gap and falls back to 30 per second', () => {
  near(frameLength([0.04, 0.04, 0.08, 0.04, 0.04]), 0.04);
  near(frameLength([]), 1 / 30);
  near(frameLength([0.04, 0.04]), 1 / 30);
  near(frameLength([0, 0, 0, 5, 9]), 1 / 30);
});

test('a frame step lands in the middle of the next or previous frame', () => {
  const f = 0.04;
  near(frameStepTarget(1.0, f, 1, 60), 26 * f + f / 2);
  near(frameStepTarget(1.0 + f / 2, f, 1, 60), 26 * f + f / 2);
  near(frameStepTarget(1.0, f, -1, 60), 24 * f + f / 2);
  assert.equal(frameStepTarget(0, f, -1, 60), 0);
  assert.equal(frameStepTarget(59.99, f, 1, 60), 60);
});

test('a click on the speed goes through the usual speeds and wraps to the slowest', () => {
  assert.equal(cycleSpeed(1), 1.25);
  assert.equal(cycleSpeed(1.5), 2);
  assert.equal(cycleSpeed(2), 0.5);
  assert.equal(cycleSpeed(0.5), 0.75);
  // From a speed the cycle does not hold (chosen in the menu), it goes to the next one above.
  assert.equal(cycleSpeed(0.2), 0.5);
  assert.equal(cycleSpeed(1.1), 1.25);
  assert.equal(cycleSpeed(5), 0.5);
});

test('a confined player refuses a jump outside the section and stops a step at its end', () => {
  const section = { a: 10, b: 20 };
  assert.equal(confineJump(section, 15), 15);
  assert.equal(confineJump(section, 10), 10);
  assert.equal(confineJump(section, 9.9), null);
  assert.equal(confineJump(section, 40), null);
  assert.equal(confineStep(section, 25), 20);
  assert.equal(confineStep(section, 2), 10);
  assert.equal(confineStep(section, 12), 12);
  // With no complete section there is nothing to be confined to.
  assert.equal(confineJump({ a: 10, b: null }, 3), 3);
  assert.equal(confineStep({ a: null, b: null }, 3), 3);
  assert.equal(confineJump({ a: 20, b: 10 }, 3), 3);
});

test('dragging a mark keeps it inside the video and apart from the other one', () => {
  const s = { a: 10, b: 20 };
  assert.deepEqual(moveEdge(s, 'a', 4, 60), { a: 4, b: 20 });
  assert.deepEqual(moveEdge(s, 'a', -5, 60), { a: 0, b: 20 });
  near(moveEdge(s, 'a', 25, 60).a as number, 19.9);
  assert.deepEqual(moveEdge(s, 'b', 45, 60), { a: 10, b: 45 });
  assert.deepEqual(moveEdge(s, 'b', 99, 60), { a: 10, b: 60 });
  near(moveEdge(s, 'b', 2, 60).b as number, 10.1);
  // A lone start can go anywhere in the video.
  assert.deepEqual(moveEdge({ a: 10, b: null }, 'a', 70, 60), { a: 60, b: null });
});

test('a typed time is read as seconds, minutes and seconds, or hours too', () => {
  assert.equal(parseTime('83'), 83);
  assert.equal(parseTime('1:23'), 83);
  assert.equal(parseTime(' 01:02:03 '), 3723);
  near(parseTime('1:23.5') as number, 83.5);
  near(parseTime('1:23,5') as number, 83.5);
  assert.equal(parseTime('0:00'), 0);
  // The first part may be any size; the ones after it stay under 60.
  assert.equal(parseTime('90:00'), 5400);
  assert.equal(parseTime('1:75'), null);
  assert.equal(parseTime('1:2:75'), null);
  assert.equal(parseTime(''), null);
  assert.equal(parseTime('abc'), null);
  assert.equal(parseTime('1::3'), null);
  assert.equal(parseTime('1:2:3:4'), null);
  assert.equal(parseTime('-5'), null);
  assert.equal(parseTime('1.5:20'), null);
});

test('playing backwards repeats the section from its end mark, and stops at the start of the video', () => {
  const none = { a: null, b: null };
  const section = { a: 10, b: 20 };
  assert.deepEqual(reverseStep(15, 1, section, 60, false), { time: 14, stop: false });
  // Reaching the start mark of the section goes back to its end mark.
  assert.deepEqual(reverseStep(10.5, 1, section, 60, false), { time: 20, stop: false });
  // A playhead that began before the section runs down to the beginning and stops there.
  assert.deepEqual(reverseStep(5, 1, section, 60, false), { time: 4, stop: false });
  assert.deepEqual(reverseStep(0.5, 1, section, 60, false), { time: 0, stop: true });
  // Without a section the beginning stops it, or repeats from the end when the whole video repeats.
  assert.deepEqual(reverseStep(0.5, 1, none, 60, false), { time: 0, stop: true });
  assert.deepEqual(reverseStep(0.5, 1, none, 60, true), { time: 60, stop: false });
  // A half-made section is no section.
  assert.deepEqual(reverseStep(0.5, 1, { a: 10, b: null }, 60, false), { time: 0, stop: true });
});
