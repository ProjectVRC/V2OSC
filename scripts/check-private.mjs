// Fails if the built program or its installer mentions the developer's computer or real VRChat IDs.
//
// Run after building the installer:  node scripts/check-private.mjs
//
// An avatar or account ID with random digits is always a match, whoever it belongs to. So the developer's own avatars
// are covered without reading any profile. IDs that start with 00000000- are made up, for tests and examples.
//
// It never prints what it found, only what kind of word it was, so its output is safe to share.
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { root, targetDir } from './paths.mjs';

const NOTICES = 'THIRD_PARTY_LICENSES.txt';

/** Taken from this computer, so none of them are written down here. */
export function privateWords(target) {
  return [
    ['user name', os.userInfo().username],
    ['home folder', os.homedir()],
    ['project folder', root],
    ['build folder', target],
    ['Cargo folder', process.env.CARGO_HOME ?? path.join(os.homedir(), '.cargo')],
  ];
}

const lower = (text) => text.replace(/[A-Z]/g, (letter) => letter.toLowerCase());
const utf8 = (text) => Buffer.from(text, 'utf8').toString('latin1');
const utf16 = (text) => Buffer.from(text, 'utf16le').toString('latin1');
const escape = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** The ways a program can write a word: both slash directions, and backslashes doubled as in JSON. */
function spellings(word) {
  const slashes = word.replaceAll('\\', '/');
  const forms = [word, slashes, word.replaceAll('\\', '\\\\'), slashes.replaceAll('/', '\\/')];
  const drive = slashes.match(/^([a-z]):(\/.*)/i);
  if (drive) forms.push(`/${drive[1]}${drive[2]}`); // Git Bash
  // Bytes are compared, and only A to Z are made lower case in them. This covers other letters in either case.
  return [
    ...new Set(forms.flatMap((form) => [form, form.toLowerCase(), form.toUpperCase()]).map(lower)),
  ];
}

const letters = '[a-z0-9]';
const ID = (nul) => {
  const hex = (count) => `(?:[0-9a-f]${nul}){${count}}`;
  const text = (word) => [...word].map((letter) => letter + nul).join('');
  const madeUp = text('00000000-');
  const parts = [8, 4, 4, 4, 12].map(hex).join(text('-'));
  return new RegExp(`(?:${text('avtr')}|${text('usr')})${text('_')}(?!${madeUp})${parts}`);
};
const IDS = [ID(''), ID('\\x00')];

/** Makes a function that tells which kinds of private words are in some bytes. */
export function scanner(words) {
  const kinds = words
    .filter(([, word]) => word.length > 3)
    .map(([kind, word]) => {
      const patterns = spellings(word).flatMap((form) => {
        const [narrow, wide] = [escape(utf8(form)), escape(utf16(form))];
        if (kind !== 'user name') return [narrow, wide];
        // A short name is also part of ordinary words.
        return [
          `(?<!${letters})${narrow}(?!${letters})`,
          `(?<!${letters}\\x00)${wide}(?!${letters}\\x00)`,
        ];
      });
      return [kind, new RegExp(patterns.join('|'))];
    });
  kinds.push(...IDS.map((pattern) => ['real-looking VRChat ID', pattern]));
  return (bytes) => {
    const text = lower(bytes.toString('latin1'));
    return [...new Set(kinds.filter(([, pattern]) => pattern.test(text)).map(([kind]) => kind))];
  };
}

/** Files under a path. Leaves out the public speech models: their dictionaries have every kind of word. */
export function files(start) {
  if (fs.statSync(start).isFile()) return [start];
  return fs
    .readdirSync(start, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => path.join(entry.parentPath, entry.name))
    .filter((file) => {
      const parts = path.relative(start, file).split(path.sep);
      return !parts.includes('model') && !/^ggml-.*\.bin$/.test(parts.at(-1));
    });
}

function find7zip() {
  const places = ['7z', path.join(process.env.ProgramFiles ?? '', '7-Zip', '7z.exe')];
  return places.find((command) => !spawnSync(command, ['i'], { stdio: 'ignore' }).error);
}

function main() {
  const target = targetDir();
  const scan = scanner(privateWords(target));
  let matches = 0;
  let count = 0;
  const check = (label, start) => {
    if (!fs.existsSync(start)) throw new Error(`${label} is missing. Build the installer first.`);
    for (const file of files(start)) {
      count += 1;
      const name = path.relative(start, file);
      for (const kind of scan(fs.readFileSync(file))) {
        matches += 1;
        console.log(`${name ? `${label}: ${name}` : label}: contains a ${kind}`);
      }
    }
  };

  const program = path.join(target, 'release/v2osc.exe');
  check('v2osc.exe', program);
  // Tauri compresses the pages inside the program, so they are read from the folder they came from.
  check('web/build', path.join(root, 'web/build'));
  check('LICENSE', path.join(root, 'LICENSE'));
  check(NOTICES, path.join(root, NOTICES));
  // Only the offline installer has the speech libraries.
  const runtime = path.join(root, 'runtime');
  if (fs.existsSync(runtime)) check('runtime', runtime);

  const folder = path.join(target, 'release/bundle/nsis');
  const installers = fs.existsSync(folder)
    ? files(folder).filter((file) => file.endsWith('-setup.exe'))
    : [];
  if (!installers.length) throw new Error('No installer found. Build it first.');
  const sevenZip = find7zip();
  for (const installer of installers) {
    const name = path.basename(installer);
    check(name, installer);
    if (!sevenZip) {
      console.log(
        `${name}: not unpacked, because 7-Zip isn't installed. Only the files that go into it were checked.`
      );
      continue;
    }
    const unpacked = fs.mkdtempSync(path.join(os.tmpdir(), 'v2osc-check-'));
    try {
      execFileSync(sevenZip, ['x', '-y', `-o${unpacked}`, installer], { stdio: 'ignore' });
      check(`${name}, unpacked`, unpacked);
      for (const file of ['LICENSE.txt', NOTICES]) {
        if (!fs.existsSync(path.join(unpacked, file))) throw new Error(`${name} has no ${file}.`);
      }
    } finally {
      fs.rmSync(unpacked, { recursive: true, force: true });
    }
  }
  console.log(`Checked ${count} files, ${matches} matches`);
  process.exitCode = matches ? 1 : 0;
}

if (import.meta.main) {
  try {
    main();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
