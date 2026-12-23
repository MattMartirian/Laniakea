import assert from 'node:assert/strict';
import { test } from 'node:test';
import { startPoint } from './resume-point.ts';

test('a followed file starts where it stopped, but starts over when it was left at the very end', () => {
  assert.equal(startPoint(42, 300), 42);
  assert.equal(startPoint(299, 300), 0);
  assert.equal(startPoint(297, 300), 0);
  assert.equal(startPoint(296, 300), 296);
});

test('nothing saved, or a length that is not known, starts at the beginning', () => {
  assert.equal(startPoint(0, 300), 0);
  assert.equal(startPoint(-5, 300), 0);
  assert.equal(startPoint(30, 0), 0);
  assert.equal(startPoint(30, NaN), 0);
});
