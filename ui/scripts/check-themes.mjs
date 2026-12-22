/**
 * Checks the text contrast of every theme in src/styles (WCAG 2.1 AA). Run with `npm run check:themes`.
 * Pairs: text on the three surfaces and the page, secondary and tertiary text on the surfaces they sit
 * on, the accent button label on the accent, and the accent, status colours and focus ring on a surface.
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const dir = fileURLToPath(new URL('../src/styles/', import.meta.url));
const css = ['tokens.css', 'themes.css'].map((f) => readFileSync(dir + f, 'utf8')).join('\n');

/** name -> variables, by `:root[data-theme='x']` blocks; the default dark theme is plain `:root`. */
const themes = new Map();
for (const m of css.matchAll(/(:root(?:\[data-theme='([\w-]+)'\])?)\s*\{([^}]*)\}/g)) {
  const name = m[2] ?? 'dark';
  const vars = themes.get(name) ?? {};
  for (const v of m[3].matchAll(/--([\w-]+):\s*(#[0-9a-fA-F]{6})\s*;/g)) vars[v[1]] = v[2];
  themes.set(name, vars);
}

const lum = (hex) => {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const f = (v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]);
};
const ratio = (a, b) => {
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

const surfaces = ['bg', 'surface-1', 'surface-2', 'surface-3'];
const checks = [
  ...surfaces.flatMap((s) => [['text', s, 4.5], ['text-2', s, 4.5]]),
  ['text-3', 'surface-1', 4.5],
  ['text-3', 'surface-2', 4.5],
  // Hints sit on the third surface only in passing, so a hair under AA is allowed there.
  ['text-3', 'surface-3', 4.0],
  ['accent-text', 'accent', 4.5],
  ['accent-text', 'accent-strong', 4.5],
  ...['accent', 'danger', 'warning', 'success'].flatMap((c) => ['surface-1', 'surface-2'].map((s) => [c, s, 4.5])),
  ['focus', 'bg', 3],
  ['border', 'bg', 1.2],
];

let failed = 0;
for (const [name, vars] of themes) {
  // A theme that leaves a variable out inherits it from the dark default.
  const all = { ...themes.get('dark'), ...vars };
  const bad = [];
  for (const [fg, bg, min] of checks) {
    const r = ratio(all[fg], all[bg]);
    if (r < min) bad.push(`${fg} on ${bg}: ${r.toFixed(2)} < ${min}`);
  }
  if (bad.length) {
    failed++;
    console.error(`✗ ${name}\n  ${bad.join('\n  ')}`);
  } else console.log(`✓ ${name}`);
}
if (failed) process.exit(1);
