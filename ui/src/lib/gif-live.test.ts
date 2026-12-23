import assert from 'node:assert/strict';
import { test } from 'node:test';
import { MAX_LIVE, requestLive } from './gif-live.ts';

test('only a few GIF thumbnails move at once, and the next one starts when a place is given back', () => {
  const granted: string[] = [];
  const give: Record<string, () => void> = {};
  for (let i = 0; i < MAX_LIVE + 2; i++) give[`g${i}`] = requestLive(`g${i}`, () => granted.push(`g${i}`));
  assert.equal(granted.length, MAX_LIVE);
  give.g0();
  assert.deepEqual(granted.slice(MAX_LIVE), [`g${MAX_LIVE}`]);
  // One that gives up while waiting never starts, and does not take the place of another.
  give[`g${MAX_LIVE + 1}`]();
  give.g1();
  assert.equal(granted.length, MAX_LIVE + 1);
  for (const key of Object.keys(give)) give[key]();
});
