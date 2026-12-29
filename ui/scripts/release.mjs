// What is published for Windows: `npm run release` (docs/release.md). From PowerShell, not Git Bash: SQLCipher needs
// Strawberry Perl.
//
// It leaves in target/release-files the installer, the zip of the portable program and their SHA-256. Both have the same
// worker and guardian; the window's program is built twice, because being portable is decided when it is built.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..');
const root = join(ui, '..');
const app = join(root, 'crates', 'laniakea-desktop');
const target = join(root, 'target');
const out = join(target, 'release-files');
const { version } = JSON.parse(readFileSync(join(app, 'tauri.conf.json'), 'utf8'));
const triple = 'x86_64-pc-windows-msvc';
const helpers = ['laniakea-worker', 'laniakea-guardian'];

function run(command, args, options = {}) {
  const done = spawnSync(command, args, { cwd: root, stdio: 'inherit', ...options });
  if (done.error) throw done.error;
  if (done.status !== 0) process.exit(done.status ?? 1);
}

function empty(dir) {
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
}

if (process.platform !== 'win32') {
  console.error('The programs for Windows are made on Windows.');
  process.exit(1);
}

// The names of the folders of this computer stay out of the programs.
process.env.CARGO_ENCODED_RUSTFLAGS = [[homedir(), 'home'], [root, 'laniakea']].map(([from, to]) => `--remap-path-prefix=${from}=${to}`).join('\x1f');

// What ships has no devtools (src/lib/devtools).
run('npm run build', [], { cwd: ui, shell: true, env: { ...process.env, LANIAKEA_DEVTOOLS: 'off' } });
run('cargo', ['build', '--release', '--locked', '-p', 'laniakea-worker', '-p', 'laniakea-guardian']);

// Tauri wants the programs it packs beside its own named by their platform.
const programs = join(target, 'bundle-programs');
empty(programs);
for (const name of helpers) copyFileSync(join(target, 'release', `${name}.exe`), join(programs, `${name}-${triple}.exe`));

// The portable one first, and copied out at once: the installed one is then built in its place. `custom-protocol` is what
// `tauri build` adds by itself: without it this would be a development build.
run('cargo', ['build', '--release', '--locked', '-p', 'laniakea-desktop', '--features', 'portable,tauri/custom-protocol']);
const folder = join(target, 'portable-files', 'Laniakea');
empty(folder);
copyFileSync(join(target, 'release', 'laniakea.exe'), join(folder, 'laniakea.exe'));
for (const name of helpers) copyFileSync(join(target, 'release', `${name}.exe`), join(folder, `${name}.exe`));
copyFileSync(join(root, 'LICENSE'), join(folder, 'LICENSE.txt'));
copyFileSync(join(app, 'portable-readme.txt'), join(folder, 'README.txt'));
empty(out);
const zip = join(out, `Laniakea_${version}_x64-portable.zip`);
// Windows' own tar writes zips too. Compress-Archive uses backslashes in the names, which other programs misread.
run(join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'tar.exe'), ['-a', '-c', '-f', zip, '-C', dirname(folder), 'Laniakea']);

const bundles = join(target, 'release', 'bundle', 'nsis');
empty(bundles);
run(`"${join(ui, 'node_modules', '.bin', 'tauri.cmd')}" build --config tauri.installer.conf.json -- --locked`, [], { cwd: app, shell: true });
const installer = readdirSync(bundles).find((name) => name.endsWith('-setup.exe'));
copyFileSync(join(bundles, installer), join(out, `Laniakea_${version}_x64-setup.exe`));

const sums = readdirSync(out).map((name) => `${createHash('sha256').update(readFileSync(join(out, name))).digest('hex')}  ${name}\n`);
writeFileSync(join(out, 'SHA256SUMS.txt'), sums.join(''));
console.log(`\n${out}\n${sums.join('')}`);
