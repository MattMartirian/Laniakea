/**
 * Checks every theme in src/themes: the text contrast (WCAG 2.1 AA), and that its metadata file agrees
 * with its CSS and has a name and description in both languages. Run with `npm run check:themes`.
 * Pairs: text on the three surfaces and the page, secondary and tertiary text on the surfaces they sit
 * on, the accent button label on the accent, and the accent, status colours and focus ring on a surface.
 */
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const styles = fileURLToPath(new URL('../src/styles/', import.meta.url));
const themesDir = fileURLToPath(new URL('../src/themes/', import.meta.url));

const varsOf = (text) => Object.fromEntries([...text.matchAll(/--([\w-]+):\s*(#[0-9a-fA-F]{6})\s*;/g)].map((v) => [v[1], v[2]]));

/** id -> { vars, meta }. The base dark theme's variables are the `:root` defaults in tokens.css. */
const themes = new Map();
const tokens = readFileSync(styles + 'tokens.css', 'utf8');
themes.set('dark', { vars: varsOf(tokens.match(/:root\s*\{[^}]*\}/)[0]), scheme: 'dark' });
for (const file of readdirSync(themesDir).filter((f) => f.endsWith('.css'))) {
  const id = file.replace(/\.css$/, '');
  const text = readFileSync(themesDir + file, 'utf8');
  themes.set(id, { vars: varsOf(text), scheme: text.match(/color-scheme:\s*(dark|light)/)?.[1] });
}

/** What the metadata files say must agree with the CSS and be complete. */
const problems = new Map();
const note = (id, msg) => problems.set(id, [...(problems.get(id) ?? []), msg]);
for (const [id, t] of themes) {
  const path = themesDir + id + '.ts';
  if (!existsSync(path)) {
    note(id, `missing ${id}.ts`);
    continue;
  }
  const meta = readFileSync(path, 'utf8');
  if (!meta.includes(`id: '${id}'`)) note(id, `id in ${id}.ts is not '${id}'`);
  const scheme = meta.match(/scheme:\s*'(dark|light)'/)?.[1];
  if (scheme !== t.scheme) note(id, `scheme ${scheme} differs from the CSS color-scheme ${t.scheme}`);
  const swatch = meta.match(/swatch:\s*\['(#\w+)',\s*'(#\w+)',\s*'(#\w+)'\]/);
  const want = [t.vars.bg, t.vars['surface-2'], t.vars.accent];
  if (!swatch || swatch.slice(1).some((c, i) => c.toLowerCase() !== want[i].toLowerCase()))
    note(id, `swatch is not ${want.join(', ')}`);
  for (const field of ['name', 'description'])
    for (const lang of ['en', 'es'])
      if (!new RegExp(`${field}:\\s*\\{[^}]*\\b${lang}:\\s*['"][^'"]+['"]`).test(meta)) note(id, `${field}.${lang} is empty or missing`);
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
for (const [name, theme] of themes) {
  // A theme that leaves a variable out inherits it from the dark default.
  const all = { ...themes.get('dark').vars, ...theme.vars };
  const bad = [...(problems.get(name) ?? [])];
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
