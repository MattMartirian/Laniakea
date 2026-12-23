import assert from 'node:assert/strict';
import { test } from 'node:test';
import { badgeFor, extensionOf } from './extensions.ts';

const none = { all: false, rare: false, on: new Set<string>() };

test('the extension is the last one, lower-case, with the usual spellings folded together', () => {
  assert.equal(extensionOf('Holiday.JPEG'), 'jpg');
  assert.equal(extensionOf('scan.tif'), 'tiff');
  assert.equal(extensionOf('a.b.PNG'), 'png');
  assert.equal(extensionOf('noext'), null);
  assert.equal(extensionOf('.hidden'), null);
  assert.equal(extensionOf('trailing.'), null);
});

test('an extension with anything but letters and digits, or too long, is not shown', () => {
  assert.equal(extensionOf('a.<b>'), null);
  assert.equal(extensionOf('a.p ng'), null);
  assert.equal(extensionOf('a.abcdefghi'), null);
});

test('each common type has its own switch, the rest follow the "less common" one, and "all" overrides both', () => {
  const gifOnly = { ...none, on: new Set(['gif']) };
  assert.equal(badgeFor('x.gif', gifOnly), 'gif');
  assert.equal(badgeFor('x.png', gifOnly), null);
  assert.equal(badgeFor('x.xyz', gifOnly), null);
  assert.equal(badgeFor('x.xyz', { ...gifOnly, rare: true }), 'xyz');
  // A common type with its switch off is not taken in by the "less common" one.
  assert.equal(badgeFor('x.png', { ...gifOnly, rare: true }), null);
  assert.equal(badgeFor('x.png', { ...gifOnly, all: true }), 'png');
  assert.equal(badgeFor('x.JPEG', { ...none, on: new Set(['jpg']) }), 'jpg');
});
