import assert from 'node:assert/strict';
import { test } from 'node:test';
import { placeTip } from './tooltip.ts';

const view = { w: 800, h: 600 };
const tip = { w: 80, h: 24 };

test('the tooltip sits below its anchor, centred on it', () => {
  const p = placeTip({ x: 400, y: 300, w: 24, h: 24 }, tip, view);
  assert.equal(p.below, true);
  assert.equal(p.x, 412 - 40);
  assert.equal(p.y, 300 + 24 + 6);
});

test('with no room below it goes above', () => {
  const p = placeTip({ x: 400, y: 570, w: 24, h: 24 }, tip, view);
  assert.equal(p.below, false);
  assert.equal(p.y, 570 - 24 - 6);
});

test('it stays inside the window at the left and right edges', () => {
  assert.equal(placeTip({ x: 0, y: 300, w: 24, h: 24 }, tip, view).x, 4);
  assert.equal(placeTip({ x: 790, y: 300, w: 24, h: 24 }, tip, view).x, 800 - 80 - 4);
});

test('it stays inside the window at the bottom and the top', () => {
  const low = placeTip({ x: 400, y: 590, w: 24, h: 24 }, tip, view);
  assert.ok(low.y + 24 <= 600 - 4);
  const high = placeTip({ x: 400, y: 0, w: 24, h: 24 }, { w: 80, h: 24 }, { w: 800, h: 40 });
  assert.ok(high.y >= 4);
});
