import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SHORTCUTS, comboFromEvent, comboProblem, formatCombo, matches, normalizeKey, parseSaved, sameCombo } from './shortcuts.ts';

const key = (k: string, mods: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey', boolean>> = {}) =>
  ({ key: k, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods }) as KeyboardEvent;

test('the defaults are valid, all need a modifier and none shares a combination', () => {
  for (const a of SHORTCUTS) {
    assert.equal(comboProblem(a.combo), null, a.id);
    for (const b of SHORTCUTS) if (a !== b) assert.equal(sameCombo(a.combo, b.combo), false, `${a.id} / ${b.id}`);
  }
});

test('a combination matches only its own modifiers and key', () => {
  const frame = SHORTCUTS.find((d) => d.id === 'framePrev')!.combo;
  assert.equal(matches(frame, key('ArrowLeft', { ctrlKey: true })), true);
  assert.equal(matches(frame, key('ArrowLeft')), false);
  assert.equal(matches(frame, key('ArrowLeft', { ctrlKey: true, shiftKey: true })), false);
  assert.equal(matches(frame, key('ArrowLeft', { ctrlKey: true, altKey: true })), false);
  // Letters do not depend on the caps lock.
  const mark = SHORTCUTS.find((d) => d.id === 'mark')!.combo;
  assert.equal(matches(mark, key('B', { ctrlKey: true })), true);
});

test('symbols ignore shift, and + is the same key as =', () => {
  const zoom = SHORTCUTS.find((d) => d.id === 'zoomIn')!.combo;
  assert.equal(matches(zoom, key('=', { ctrlKey: true })), true);
  assert.equal(matches(zoom, key('+', { ctrlKey: true, shiftKey: true })), true);
  assert.equal(normalizeKey(' '), 'Space');
});

test('a modifier alone is not a combination', () => {
  assert.equal(comboFromEvent(key('Control', { ctrlKey: true })), null);
  assert.equal(comboFromEvent(key('Shift', { shiftKey: true })), null);
});

test('a combination needs a real modifier and may not take a system one', () => {
  const base = { ctrl: false, alt: false, shift: false, meta: false };
  assert.equal(comboProblem({ ...base, key: 'a' }), 'noModifier');
  assert.equal(comboProblem({ ...base, shift: true, key: 'a' }), 'noModifier');
  assert.equal(comboProblem({ ...base, shift: true, key: 'ArrowLeft' }), null);
  assert.equal(comboProblem({ ...base, alt: true, key: 'F4' }), 'reserved');
  assert.equal(comboProblem({ ...base, ctrl: true, key: 'w' }), 'reserved');
  assert.equal(comboProblem({ ...base, ctrl: true, key: 'k' }), null);
});

test('a combination is written for people', () => {
  assert.equal(formatCombo({ ctrl: true, alt: false, shift: true, meta: false, key: 'ArrowLeft' }), 'Ctrl + Shift + ←');
  assert.equal(formatCombo({ ctrl: true, alt: false, shift: false, meta: false, key: 'f' }), 'Ctrl + F');
  assert.equal(formatCombo({ ctrl: true, alt: false, shift: false, meta: false, key: '=' }), 'Ctrl + +');
});

test('saved combinations are read with care', () => {
  assert.deepEqual(parseSaved(null), {});
  assert.deepEqual(parseSaved('not json'), {});
  assert.deepEqual(parseSaved('[1]'), {});
  const saved = parseSaved(
    JSON.stringify({
      mark: { ctrl: true, key: 'K' },
      mute: { key: 'm' }, // no modifier: dropped
      info: { ctrl: true, key: 'w' }, // reserved: dropped
      nothing: { ctrl: true, key: 'x' }, // not a shortcut: dropped
      rotate: { ctrl: true, key: 42 }, // not text: dropped
    }),
  );
  assert.deepEqual(Object.keys(saved), ['mark']);
  assert.equal(saved.mark.key, 'k');
  assert.equal(saved.mark.alt, false);
});
