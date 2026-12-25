// Fast loop for the desktop app: `npm run desktop`.
//
// Runs `tauri dev` on crates/laniakea-desktop. Tauri starts the Vite dev
// server in desktop mode (hot reload for everything in ui/), builds the app
// in debug and restarts it when Rust code changes. LANIAKEA_DEV_URL tells the
// app to open the Vite server instead of the UI the service embeds.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..');
const app = join(ui, '..', 'crates', 'laniakea-desktop');
const tauri = join(ui, 'node_modules', '.bin', process.platform === 'win32' ? 'tauri.cmd' : 'tauri');

// A fresh checkout or worktree has no node_modules yet, so there is no tauri to run.
if (!existsSync(tauri)) {
  console.error(`Tauri is not installed in ${ui}.\nRun \`npm install\` in that folder first, then \`npm run desktop\` again.`);
  process.exit(1);
}

// The app starts the media worker and the key guardian itself, from next to its own executable, so both
// must be built too.
const built = spawnSync('cargo', ['build', '-p', 'laniakea-worker', '-p', 'laniakea-guardian'], { cwd: app, stdio: 'inherit' });
if (built.error) {
  console.error(`Could not run cargo: ${built.error.message}`);
  process.exit(1);
}
if (built.status !== 0) process.exit(built.status ?? 1);

// One command string: the .cmd shim needs a shell on Windows, and a shell with an args array is deprecated.
const quote = (arg) => (/^[\w./:=@-]+$/.test(arg) ? arg : `"${arg.replaceAll('"', '\\"')}"`);
const child = spawn([`"${tauri}"`, 'dev', ...process.argv.slice(2).map(quote)].join(' '), {
  cwd: app,
  stdio: 'inherit',
  shell: true,
  env: { ...process.env, LANIAKEA_DEV_URL: 'http://127.0.0.1:5173' },
});
child.on('exit', (code) => process.exit(code ?? 1));
