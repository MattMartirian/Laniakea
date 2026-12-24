/**
 * Checks that every animation goes through the motion module, so that with animations set to "none" (GDD INV-V1,
 * V-07) nothing moves. Run with `npm run check:motion`. It reads the source and fails on:
 *  - a CSS `transition`/`animation` with a literal time (`220ms`, `0.9s`) outside a `[data-motion=...]` rule: durations
 *    must be `var(--m-micro)` or `var(--m-view)`, which are 0 when the level is "none";
 *  - `scroll-behavior: smooth` or `behavior: 'smooth'`, which ignore the setting;
 *  - a Svelte transition, `in:`, `out:` or `animate:` directive that is not one of the motion module's;
 *  - a `.animate(...)` call in a file that does not import the motion module, or with a literal `duration`;
 *  - a `requestAnimationFrame` loop in a file that does not import the motion module, unless the file is in the list
 *    below of loops that are content (video, GIF, a visualiser) or plain bookkeeping, not interface animation.
 */
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../src/', import.meta.url));

/** Files with a requestAnimationFrame that is not interface motion, and why. A new file never gets in unnoticed. */
const FRAME_LOOPS_THAT_ARE_NOT_UI_MOTION = {
  'App.svelte': 'focuses an input on the next frame',
  'components/AudioVisual.svelte': 'draws the audio being played (content); its view change goes through motion',
  'components/ImageView.svelte': 'follows the frames of a video shown as an image (content)',
  'components/wizard/Wizard.svelte': 'reads a measurement on the next frame; its spinner is off at "none"',
  'lib/gif-player.ts': 'plays a GIF (content)',
  'lib/video-controls.svelte.ts': 'follows playback and plays it backwards (content)',
};

const files = [];
const walk = (dir) => {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.isDirectory()) walk(dir + entry.name + '/');
    else if (/\.(svelte|css|ts)$/.test(entry.name) && !/\.test\.ts$/.test(entry.name)) files.push(dir + entry.name);
  }
};
walk(root);

const problems = [];
const note = (file, line, msg) => problems.push(`${file.slice(root.length)}:${line}: ${msg}`);

const MOTION_IMPORT = /from\s+['"][^'"]*motion\/(index\.svelte|transitions)['"]/;
const transitionNames = new Set([...readFileSync(root + 'lib/motion/transitions.ts', 'utf8').matchAll(/export function (\w+)/g)].map((m) => m[1]));
const TIME = /(?<![\w.-])\d*\.?\d+(ms|s)\b/;

for (const file of files) {
  const text = readFileSync(file, 'utf8');
  const lines = text.split('\n');
  const rel = file.slice(root.length);
  const importsMotion = MOTION_IMPORT.test(text) || rel.startsWith('lib/motion/');

  lines.forEach((raw, i) => {
    const line = raw.replace(/\/\*.*?\*\//g, '').replace(/\/\/.*$/, (m) => (raw.includes('://') ? m : ''));
    const n = i + 1;

    // CSS declarations with a literal time, outside a rule that names the motion level.
    if (/^\s*(transition|animation)(-duration|-delay)?\s*:/.test(line)) {
      const value = line.replace(/var\(--m-[\w-]+\)/g, '');
      if (TIME.test(value)) {
        let selector = '';
        for (let k = i - 1; k >= Math.max(0, i - 4); k--) {
          selector = lines[k] + ' ' + selector;
          if (/\{\s*$/.test(lines[k])) break;
        }
        if (!selector.includes('data-motion')) note(file, n, 'a literal time in a transition or animation: use var(--m-micro) or var(--m-view), or put it in a [data-motion] rule');
      }
    }
    if (/scroll-behavior\s*:\s*smooth/.test(line) || /behavior\s*:\s*['"]smooth['"]/.test(line)) note(file, n, 'smooth scrolling ignores the motion setting');

    // Svelte directives inside a tag.
    for (const m of line.matchAll(/<[^<>]*?\s(transition|in|out|animate):(\w+)/g)) {
      if (!transitionNames.has(m[2]) && !(importsMotion && /^fade(In|Out)$/.test(m[2]))) note(file, n, `the ${m[1]}:${m[2]} directive is not one of the motion module's`);
    }

    if (/\.animate\(/.test(line) && !importsMotion) note(file, n, 'an .animate() call in a file that does not use the motion module');
    if (/(?<![.\w])duration\s*:\s*\d/.test(line)) note(file, n, 'a literal duration: take it from motion.duration()');
    if (/requestAnimationFrame\(/.test(line) && !importsMotion && !(rel in FRAME_LOOPS_THAT_ARE_NOT_UI_MOTION)) {
      note(file, n, 'a frame loop in a file that does not use the motion module (add the file to the list in check-motion.mjs only if it is content, not interface motion)');
    }
  });
}

for (const [file] of Object.entries(FRAME_LOOPS_THAT_ARE_NOT_UI_MOTION)) {
  if (!files.includes(root + file)) problems.push(`check-motion.mjs lists ${file}, which does not exist`);
}

if (problems.length > 0) {
  console.error(problems.join('\n'));
  console.error(`\n${problems.length} problem(s): with animations set to "none" these would still move.`);
  process.exit(1);
}
console.log(`motion check passed (${files.length} files)`);
