// Fast loop for the desktop app: `npm run desktop`.
//
// Runs `tauri dev` on crates/laniakea-desktop. Tauri starts the Vite dev
// server in desktop mode (hot reload for everything in ui/), builds the app
// in debug and restarts it when Rust code changes. LANIAKEA_DEV_URL tells the
// app to open the Vite server instead of the UI the service embeds.
import { spawn, spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ui = join(dirname(fileURLToPath(import.meta.url)), '..');
const app = join(ui, '..', 'crates', 'laniakea-desktop');
const tauri = join(ui, 'node_modules', '.bin', process.platform === 'win32' ? 'tauri.cmd' : 'tauri');

// The app starts the media worker and the key guardian itself, from next to its own executable, so both
// must be built too.
const built = spawnSync('cargo', ['build', '-p', 'laniakea-worker', '-p', 'laniakea-guardian'], { cwd: app, stdio: 'inherit', shell: true });
if (built.status !== 0) process.exit(built.status ?? 1);

const child = spawn(`"${tauri}"`, ['dev', ...process.argv.slice(2)], {
  cwd: app,
  stdio: 'inherit',
  shell: true,
  env: { ...process.env, LANIAKEA_DEV_URL: 'http://127.0.0.1:5173' },
});
child.on('exit', (code) => process.exit(code ?? 1));
