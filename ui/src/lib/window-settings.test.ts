import assert from 'node:assert/strict';
import { test } from 'node:test';
import { restoreWindowSettings, saveWindowSettings } from './window-settings.ts';

function storage(entries: Record<string, string>): Storage {
  const map = new Map(Object.entries(entries));
  return {
    get length() {
      return map.size;
    },
    key: (i) => [...map.keys()][i] ?? null,
    getItem: (key) => map.get(key) ?? null,
    setItem: (key, value) => void map.set(key, value),
    removeItem: (key) => void map.delete(key),
    clear: () => map.clear(),
  };
}

const read = (s: Storage) => Object.fromEntries(Array.from({ length: s.length }, (_, i) => [s.key(i), s.getItem(s.key(i) as string)]));

test('a restore brings back what was saved and drops what was set since', () => {
  const saved = saveWindowSettings(storage({ 'laniakea.theme': 'sand', 'laniakea.thumbLog': 'on', other: 'x' }));
  assert.deepEqual(JSON.parse(saved), { 'laniakea.theme': 'sand' });
  const now = storage({ 'laniakea.theme': 'dark', 'laniakea.sort': 'name', 'laniakea.debugDrag': 'on', other: 'y' });
  restoreWindowSettings(saved, now);
  assert.deepEqual(read(now), { 'laniakea.theme': 'sand', 'laniakea.debugDrag': 'on', other: 'y' });
});

test('settings are left alone by text that is not settings, and other keys never get in', () => {
  const now = storage({ 'laniakea.theme': 'dark' });
  for (const text of ['', 'nonsense', '[]', 'null', '7']) restoreWindowSettings(text, now);
  assert.deepEqual(read(now), { 'laniakea.theme': 'dark' });
  restoreWindowSettings('{"evil":"1","laniakea.sort":3}', now);
  assert.deepEqual(read(now), {});
});
