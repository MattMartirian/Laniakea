import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parseHidden, withHidden } from './file-types.ts';

test('a saved choice keeps only known kinds, once each, in the list order', () => {
  assert.deepEqual(parseHidden('["video","image","video","pdf",5]'), ['image', 'video']);
  assert.deepEqual(parseHidden(null), []);
  assert.deepEqual(parseHidden('not json'), []);
  assert.deepEqual(parseHidden('{"a":1}'), []);
});

test('hiding and showing a kind keeps the rest and the order, and ignores unknown kinds', () => {
  assert.deepEqual(withHidden([], 'audio', true), ['audio']);
  assert.deepEqual(withHidden(['audio'], 'gif', true), ['gif', 'audio']);
  assert.deepEqual(withHidden(['gif', 'audio'], 'gif', false), ['audio']);
  assert.deepEqual(withHidden(['audio'], 'audio', true), ['audio']);
  assert.deepEqual(withHidden(['audio'], 'pdf', true), ['audio']);
});
