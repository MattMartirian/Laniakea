import assert from 'node:assert/strict';
import { test } from 'node:test';
import { placeTip } from './tooltip.ts';

const view = { w: 800, h: 600 };
const tip = { w: 80, h: 24 };

test('the tooltip sits above its anchor, centred on it', () => {
  const p = placeTip({ x: 400, y: 300, w: 24, h: 24 }, tip, view);
  assert.equal(p.below, false);
  assert.equal(p.x, 412 - 40);
  assert.equal(p.y, 300 - 24 - 6);
});

test('with no room above it goes below', () => {
  const p = placeTip({ x: 400, y: 10, w: 24, h: 24 }, tip, view);
  assert.equal(p.below, true);
  assert.equal(p.y, 10 + 24 + 6);
});

test('it stays inside the window at the left and right edges', () => {
  assert.equal(placeTip({ x: 0, y: 300, w: 24, h: 24 }, tip, view).x, 4);
  assert.equal(placeTip({ x: 790, y: 300, w: 24, h: 24 }, tip, view).x, 800 - 80 - 4);
});

test('it stays inside the window at the bottom', () => {
  const p = placeTip({ x: 400, y: 590, w: 24, h: 24 }, tip, view);
  assert.ok(p.y + 24 <= 600 - 4);
});
