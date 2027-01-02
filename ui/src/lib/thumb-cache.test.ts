import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Recent, roomFor } from './thumb-cache.ts';

test('the one not seen for longest goes first when there is no room', () => {
  const recent = new Recent<number>(2);
  recent.keep('a', recent.age, () => 1);
  recent.keep('b', recent.age, () => 2);
  assert.ok(recent.has('a'));
  recent.keep('c', recent.age, () => 3);
  assert.deepEqual(['a', 'b', 'c'].map((key) => recent.has(key)), [true, false, true]);
});

test('a computer with less memory keeps fewer', () => {
  assert.ok(roomFor(8) > roomFor(4) && roomFor(4) > roomFor(2));
  assert.ok(roomFor(undefined) <= roomFor(4));
});

test('one that is here is not made again, and clearing lets go of all', () => {
  const recent = new Recent<number>(2);
  recent.keep('a', recent.age, () => 1);
  recent.keep('a', recent.age, () => assert.fail('made twice'));
  recent.clear();
  assert.equal(recent.has('a'), false);
});

test('what was on its way when all was let go of does not get back in', () => {
  const gone: number[] = [];
  const recent = new Recent<number>(1, (held) => gone.push(held));
  const asked = recent.age;
  recent.keep('a', asked, () => 1);
  recent.keep('b', asked, () => 2);
  recent.clear();
  assert.deepEqual(gone, [1, 2]);
  recent.keep('c', asked, () => assert.fail('kept after the lock'));
  assert.equal(recent.has('c'), false);
});
