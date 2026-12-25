import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CUSTOM_GROUPS, baseColors, cleanName, contrast, customCss, isHexColor, isUserThemeId, sanitize } from './custom-theme.ts';
import { THEME_VARS } from './theme-vars.ts';

test('a base theme sets every colour variable a theme fade blends', () => {
  for (const scheme of ['dark', 'light'] as const) {
    const colors = baseColors(scheme);
    assert.deepEqual(Object.keys(colors).sort(), [...THEME_VARS].sort());
    assert.ok(Object.values(colors).every(isHexColor));
  }
});

test('anything that is not a #rrggbb colour is dropped for the base colour', () => {
  const colors = sanitize({ bg: 'red', text: '#FFAA00', accent: 'url(javascript:alert(1))', bogus: '#000000', border: '#12345' }, 'dark');
  assert.equal(colors.bg, baseColors('dark').bg);
  assert.equal(colors.text, '#ffaa00');
  assert.equal(colors.accent, baseColors('dark').accent);
  assert.equal(colors.border, baseColors('dark').border);
  assert.equal('bogus' in colors, false);
});

test('a stored value that is not an object gives the base theme', () => {
  for (const raw of [null, 5, 'x', [], undefined]) assert.deepEqual(sanitize(raw, 'light'), baseColors('light'));
});

test('the style rule has the scheme and every variable, and only colours', () => {
  const css = customCss(baseColors('dark'), 'dark', 'my-abc123');
  assert.match(css, /color-scheme: dark;/);
  for (const name of THEME_VARS) assert.match(css, new RegExp(`--${name}: #[0-9a-f]{6};`));
  assert.equal(css.includes('url('), false);
});

test('contrast is 21 for black on white and 1 for the same colour', () => {
  assert.ok(Math.abs(contrast('#000000', '#ffffff') - 21) < 0.01);
  assert.equal(contrast('#123456', '#123456'), 1);
});

test('the builder groups list every variable once', () => {
  const grouped = CUSTOM_GROUPS.flatMap((g) => g.vars);
  assert.deepEqual([...grouped].sort(), [...THEME_VARS].sort());
});

test('only a generated id or the draft can name a rule, and a bad one gives no rule at all', () => {
  assert.ok(isUserThemeId('my-k3j9x') && isUserThemeId('draft'));
  for (const id of ['dark', "my-'] { x", 'my-', 'MY-ABC', '', 5, null]) assert.equal(isUserThemeId(id), false);
  assert.equal(customCss(baseColors('dark'), 'dark', "x'] body { background: url(//e) } [a='"), '');
});

test('a name loses control characters and angle brackets and is cut at 40', () => {
  assert.equal(cleanName('  <b>My</b>\ttheme\n '), 'bMy/btheme');
  assert.equal(cleanName('x'.repeat(100)).length, 40);
  assert.equal(cleanName(7), '');
});
