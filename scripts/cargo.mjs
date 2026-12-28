// Runs cargo for the Tauri CLI ("runner" in tauri.conf.json), without this computer's folders in the program.
//
// Rust writes the full path of a source file into every panic message, and for crates that is a folder in the
// developer's home. Cargo's `trim-paths` setting removes them, but it is stable only from Rust 1.101, and an older Cargo
// refuses a Cargo.toml that has it. rustc's own option works in every version. It needs the paths of this computer, so
// it can't be written in .cargo/config.toml. When Rust 1.101 is the oldest version to support, replace this file with
// `trim-paths = "object"` under [profile.release].
import { execFileSync, spawnSync } from 'node:child_process';
import { homedir } from 'node:os';
import path from 'node:path';
import { targetDir } from './paths.mjs';

const args = process.argv.slice(2);
const env = { ...process.env };

if (args.includes('--release')) {
  const sysroot = execFileSync('rustc', ['--print', 'sysroot'], { encoding: 'utf8' }).trim();
  // rustc uses the last one that matches, so the folders inside another folder come after it.
  const renamed = [
    [homedir(), '/home'],
    [env.CARGO_HOME ?? path.join(homedir(), '.cargo'), '/cargo'],
    [sysroot, '/rust'],
    [path.resolve(import.meta.dirname, '..'), '/v2osc'],
    [targetDir(), '/target'],
  ];
  // The encoded form allows spaces in paths. Cargo ignores RUSTFLAGS when it is set, so those are moved into it.
  const flags = env.CARGO_ENCODED_RUSTFLAGS?.split('\x1f') ?? env.RUSTFLAGS?.split(/\s+/) ?? [];
  flags.push(...renamed.map(([from, to]) => `--remap-path-prefix=${from}=${to}`));
  env.CARGO_ENCODED_RUSTFLAGS = flags.filter(Boolean).join('\x1f');
}

const result = spawnSync('cargo', args, { stdio: 'inherit', env });
if (result.error) throw result.error;
process.exit(result.status ?? 1);
