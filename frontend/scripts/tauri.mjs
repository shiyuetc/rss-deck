import { spawn } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { resolve } from 'node:path';

// Sibling directories are explicit; no global CLI or persistent environment changes.
const frontend = fileURLToPath(new URL('../', import.meta.url));
const root = resolve(frontend, '..');
const temp = resolve(root, '.cache/tmp');
mkdirSync(temp, { recursive: true });
const child = spawn(process.execPath, [
  resolve(frontend, 'node_modules/@tauri-apps/cli/tauri.js'),
  ...process.argv.slice(2),
], {
  cwd: root,
  stdio: 'inherit',
  env: {
    ...process.env,
    TAURI_APP_PATH: resolve(root, 'backend'),
    TAURI_FRONTEND_PATH: frontend,
    CARGO_HOME: resolve(root, '.cache/cargo'),
    CARGO_TARGET_DIR: resolve(root, 'backend/target'),
    WEBVIEW2_USER_DATA_FOLDER: resolve(root, '.cache/webview2'),
    TEMP: temp,
    TMP: temp,
  },
});
child.on('error', (error) => { console.error(error); process.exitCode = 1; });
child.on('exit', (code) => { process.exitCode = code ?? 1; });
