import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { THEME_VARS } from './theme-vars.ts';

const src = new URL('..', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1');

function files(dir: string, ext: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? files(path, ext) : path.endsWith(ext) ? [path] : [];
  });
}

test('every colour variable in the design tokens is in the theme fade, so none snaps', () => {
  const tokens = readFileSync(join(src, 'styles', 'tokens.css'), 'utf8');
  const colours = [...tokens.matchAll(/^\s*--([\w-]+):\s*#[0-9a-fA-F]{6}\s*;/gm)].map((m) => m[1]);
  assert.ok(colours.length > 20);
  const missing = colours.filter((name) => !(THEME_VARS as readonly string[]).includes(name));
  assert.deepEqual(missing, []);
});

test('no component picks its colours by the light or dark scheme directly, which would switch without fading', () => {
  const offenders = files(src, '.svelte').filter((f) => /\[data-scheme/.test(readFileSync(f, 'utf8')));
  assert.deepEqual(offenders, []);
});
