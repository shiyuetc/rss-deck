import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { resolve } from 'node:path';

// Start at the project root so Tauri can discover both sibling directories.
const frontend = fileURLToPath(new URL('../', import.meta.url));
const root = resolve(frontend, '..');
const child = spawn(process.execPath, [
  resolve(frontend, 'node_modules/@tauri-apps/cli/tauri.js'),
  ...process.argv.slice(2),
], {
  cwd: root,
  stdio: 'inherit',
});
child.on('error', (error) => { console.error(error); process.exitCode = 1; });
child.on('exit', (code) => { process.exitCode = code ?? 1; });
