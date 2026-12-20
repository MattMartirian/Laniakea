// Fails when a locale file is missing keys from en.json or has extra ones
// (GDD 9: a test warns when a translation is missing).
import { readFileSync } from 'node:fs';

const dir = new URL('../src/lib/i18n/', import.meta.url);
const load = (name) => JSON.parse(readFileSync(new URL(`${name}.json`, dir), 'utf8'));

const en = Object.keys(load('en'));
let failed = false;
for (const locale of ['es']) {
  const keys = new Set(Object.keys(load(locale)));
  const missing = en.filter((k) => !keys.has(k));
  const extra = [...keys].filter((k) => !en.includes(k));
  if (missing.length || extra.length) {
    failed = true;
    if (missing.length) console.error(`${locale}: missing ${missing.join(', ')}`);
    if (extra.length) console.error(`${locale}: extra ${extra.join(', ')}`);
  }
}
console.log(failed ? 'i18n check failed' : 'i18n check passed');
process.exit(failed ? 1 : 0);
