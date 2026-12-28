import { execFileSync } from 'node:child_process';
import path from 'node:path';

export const root = path.resolve(import.meta.dirname, '..');
export const target = 'x86_64-pc-windows-msvc';

export function cargo(...args) {
  return execFileSync('cargo', args, { cwd: root, encoding: 'utf8', maxBuffer: 1 << 30 });
}

/** The build folder, which CARGO_TARGET_DIR or the developer's Cargo settings can move. */
export function targetDir() {
  const metadata = JSON.parse(cargo('metadata', '--locked', '--no-deps', '--format-version', '1'));
  return path.normalize(metadata.target_directory);
}
