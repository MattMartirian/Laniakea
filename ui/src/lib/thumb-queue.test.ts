import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ThumbQueue } from './thumb-queue.ts';

const settle = () => new Promise<void>((done) => setTimeout(done));

/** A queue of cards at a position, seen from a place that can move. */
function bench(room: number) {
  const seen = { at: 0 };
  const granted: number[] = [];
  const queue = new ThumbQueue<number>((card) => Math.abs(card - seen.at), room);
  return { queue, seen, granted, ask: (card: number) => queue.request(card, () => granted.push(card)) };
}

test('only a few are asked for at once, and one that ends lets the next in', async () => {
  const { granted, ask } = bench(2);
  const ends = [0, 1, 2, 3].map(ask);
  await settle();
  assert.deepEqual(granted, [0, 1]);
  ends[0]();
  await settle();
  assert.deepEqual(granted, [0, 1, 2]);
});

test('what is on screen now goes before what was when it asked', async () => {
  const { seen, granted, ask } = bench(1);
  const end = ask(0);
  await settle();
  [1, 2, 50].forEach(ask);
  seen.at = 50;
  end();
  await settle();
  assert.deepEqual(granted, [0, 50]);
});

test('a card that leaves the line is never asked for and takes no place', async () => {
  const { granted, ask } = bench(1);
  const first = ask(0);
  await settle();
  const passing = Array.from({ length: 500 }, (_, i) => ask(i + 1));
  passing.forEach((leave) => leave());
  ask(1000);
  first();
  await settle();
  assert.deepEqual(granted, [0, 1000]);
});

test('giving a place back twice frees it once', async () => {
  const { granted, ask } = bench(1);
  const first = ask(0);
  await settle();
  first();
  first();
  [1, 2].forEach(ask);
  await settle();
  assert.deepEqual(granted, [0, 1]);
});

test('nothing is asked for while it is held, and what is left is served after', async () => {
  const { queue, granted, ask } = bench(2);
  queue.hold(true);
  const passing = ask(1);
  ask(2);
  await settle();
  assert.deepEqual(granted, []);
  passing();
  queue.hold(false);
  await settle();
  assert.deepEqual(granted, [2]);
});
