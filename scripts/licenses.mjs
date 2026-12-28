// Builds the pages, then writes THIRD_PARTY_LICENSES.txt with the licence of everything that goes into the installer.
// The Tauri CLI runs it before every build. By hand:  node scripts/licenses.mjs
//
// It stops when a package has no licence text. Then read the licence in the package's repository, save it unchanged in
// scripts/licenses/ and add the package to `reviewed`. Never write a copyright line yourself.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { cargo, root, target } from './paths.mjs';

const OUTPUT = path.join(root, 'THIRD_PARTY_LICENSES.txt');
const web = path.join(root, 'web');

// Packages published without their licence text. The text is a copy of the one in the package's repository, and
// `license` is what the package declared when that was checked, so a changed licence is noticed.
export const reviewed = {
  'alloc-stdlib': { license: 'BSD-3-Clause', text: 'alloc-no-stdlib.txt' }, // same repository as alloc-no-stdlib
  selectors: { license: 'MPL-2.0', text: 'mpl-2.0.txt' }, // its files only point to the MPL
  'webview2-com': { license: 'MIT', text: 'webview2-rs.txt' },
  'webview2-com-sys': { license: 'MIT', text: 'webview2-rs.txt' },
  'whisper-rs-sys': { license: 'Unlicense', text: 'unlicense.txt' }, // same repository as whisper-rs
};

// Crates with C code or ready-made libraries inside. Those can have other authors than the crate, so a new one has to
// be looked at. Each entry returns the notices the crate's own licence files don't have.
export const native = {
  'whisper-rs-sys': (dir) => [
    // whisper.cpp/LICENSE is found like any other licence file.
    openingComment(path.join(dir, 'whisper.cpp/ggml/src/ggml-cpu/llamafile/sgemm.cpp')),
    ownText('yarn.txt'), // rope_yarn in ggml-cpu/ops.cpp
  ],
  'libsqlite3-sys': (dir) => [sqliteNotice(path.join(dir, 'sqlite3/sqlite3.c'))],
  'webview2-com-sys': () => [ownText('webview2-sdk.txt')], // Microsoft's WebView2Loader
  windows_x86_64_msvc: () => [], // only lists the functions in Windows' own libraries
  'brotli-decompressor': () => [], // a script that isn't compiled
  walkdir: () => [], // a comparison that isn't compiled
};

// The licences that code in a GPL-3.0 program may have, from https://www.gnu.org/licenses/license-list.html
// prettier-ignore
const COMPATIBLE = new Set([
  '0BSD', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', 'BSL-1.0', 'CC0-1.0', 'GPL-3.0-or-later', 'ISC', 'MIT', 'MIT-0',
  'MPL-2.0', 'Unicode-3.0', 'Unlicense', 'Zlib',
]);

/** Whether a package's licence, such as "(MIT OR Apache-2.0) AND Unicode-3.0", allows use in a GPL-3.0 program. */
export function compatible(expression) {
  const tokens = (expression ?? '').replaceAll('/', ' OR ').match(/[()]|[^\s()]+/g) ?? [];
  const either = () => {
    let ok = both();
    while (tokens[0] === 'OR') {
      tokens.shift();
      ok = both() || ok;
    }
    return ok;
  };
  const both = () => {
    let ok = one();
    while (tokens[0] === 'AND') {
      tokens.shift();
      ok = one() && ok;
    }
    return ok;
  };
  const one = () => {
    const token = tokens.shift();
    if (token !== '(') return COMPATIBLE.has(token);
    const ok = either();
    return tokens.shift() === ')' && ok;
  };
  return either() && tokens.length === 0;
}

const read = (file) =>
  fs
    .readFileSync(file, 'utf8')
    .replace(/^\uFEFF/, '')
    .replaceAll('\r\n', '\n');
const ownText = (name) => read(path.join(root, 'scripts/licenses', name));

function required(file, pattern) {
  const found = read(file).match(pattern);
  if (!found)
    throw new Error(`The notice in ${path.basename(file)} has moved. Update scripts/licenses.mjs.`);
  return found[0];
}

function openingComment(file) {
  return required(file, /^(\/\/.*\n)+/).replace(/^\/\/ ?/gm, '');
}

function sqliteNotice(file) {
  return `SQLite\n\n${required(file, /The author disclaims copyright[^]*?taking more than you give\./).replace(/^\*\* ?/gm, '')}`;
}

function files(dir) {
  return fs
    .readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => path.join(entry.parentPath, entry.name))
    .filter((file) => !path.relative(dir, file).split(path.sep).includes('node_modules'))
    .sort();
}

/** The licence texts inside a package, also in subfolders, where copied code has its own. */
export function licenceTexts(dir) {
  return files(dir)
    .filter((file) => /^(un)?licen[sc]e|^copying|^copyright|^notice/i.test(path.basename(file)))
    .filter((file) => !/\.(spdx|rs|js|ts|html|json|toml)$/i.test(file))
    .map(read)
    .filter((text) => text.trim());
}

/** Every licence text for one package. Throws when there is none, or when the package can't be in a GPL program. */
export function collect({ name, version, license, dir }) {
  const id = `${name} ${version}`;
  if (!compatible(license))
    throw new Error(`${id}: "${license}" is not known to be compatible with GPL-3.0.`);
  const texts = licenceTexts(dir);
  const review = reviewed[name];
  if (review) {
    if (review.license !== license)
      throw new Error(`${id}: the licence changed to "${license}". Review it again.`);
    texts.unshift(ownText(review.text));
  }
  // A copyright line or a link to a file outside the package is not a licence.
  if (!texts.some((text) => text.length > 400)) {
    throw new Error(
      `${id}: no licence text in the package. Review it, then add it to scripts/licenses.mjs.`
    );
  }
  if (files(dir).some((file) => /\.(c|cc|cpp|cxx|asm|s|lib|a|dll)$/i.test(file))) {
    if (!native[name])
      throw new Error(
        `${id}: has native code. Review whose it is, then add it to scripts/licenses.mjs.`
      );
    texts.push(...native[name](dir));
  }
  return texts;
}

/** The crates linked into the program: not the ones that only run while building, tests, or other systems' crates. */
function crates() {
  const tree = cargo(
    ...[
      'tree',
      '--locked',
      '--package',
      'v2osc',
      '--target',
      target,
      '--edges',
      'normal,no-proc-macro',
    ],
    ...['--prefix', 'none', '--format', '{p}']
  );
  const shipped = new Set(tree.split('\n').map((line) => line.split(' ').slice(0, 2).join(' ')));
  const metadata = JSON.parse(
    cargo('metadata', '--locked', '--format-version', '1', '--filter-platform', target)
  );
  return metadata.packages
    .filter((crate) => crate.source && shipped.has(`${crate.name} v${crate.version}`))
    .map(({ name, version, license, manifest_path }) => ({
      ...{ name, version, license, dir: path.dirname(manifest_path) },
      url: `https://crates.io/crates/${name}/${version}`,
    }));
}

function npmPackage(file) {
  for (let dir = path.dirname(file); dir !== path.dirname(dir); dir = path.dirname(dir)) {
    const manifest = path.join(dir, 'package.json');
    if (!fs.existsSync(manifest)) continue;
    const { name, version, license } = JSON.parse(read(manifest));
    // Some packages have a package.json without a name in a subfolder.
    if (name && version)
      return {
        name,
        version,
        license,
        dir,
        url: `https://www.npmjs.com/package/${name}/v/${version}`,
      };
  }
  throw new Error(`No package.json for ${file}`);
}

/** Builds web/build, and returns the npm packages whose code is in it. */
async function pages() {
  process.chdir(web);
  const vite = await import(pathToFileURL(path.join(web, 'node_modules/vite/dist/node/index.js')));
  const ids = new Set();
  const collector = {
    name: 'v2osc-licences',
    generateBundle(_, bundle) {
      if (this.environment.name !== 'client') return; // the server's code only makes index.html
      for (const chunk of Object.values(bundle)) {
        for (const [id, module] of Object.entries(chunk.modules ?? {}))
          if (module.renderedLength) ids.add(id);
        for (const file of chunk.originalFileNames ?? []) ids.add(path.resolve(web, file));
      }
    },
  };
  // What the `vite build` command does.
  const builder = await vite.createBuilder({ plugins: [collector] }, null);
  await builder.buildApp();
  process.chdir(root);

  const viteDir = fs.realpathSync(path.join(web, 'node_modules/vite'));
  // Small helpers the bundler adds itself have no file.
  const helpers = {
    '\0vite/': path.join(viteDir, 'package.json'),
    '\0rolldown/': fs.realpathSync(path.join(viteDir, '../rolldown/package.json')),
  };
  const found = new Map();
  for (const id of ids) {
    const helper = Object.keys(helpers).find((prefix) => id.startsWith(prefix));
    const file = helper ? helpers[helper] : id.split('?')[0];
    if (!helper && !path.isAbsolute(file))
      throw new Error(`Unknown code in the pages: ${JSON.stringify(id)}`);
    if (!helper && !file.split(/[\\/]/).includes('node_modules')) continue; // our own
    const item = npmPackage(file);
    found.set(`${item.name} ${item.version}`, item);
  }
  if (
    !found.has(`svelte ${npmPackage(path.join(web, 'node_modules/svelte/package.json')).version}`)
  ) {
    throw new Error('Svelte was not found in the pages, so the list of packages is wrong.');
  }
  return [...found.values()];
}

/** Gives each different text one number, because hundreds of packages share the same Apache licence. */
export function numbered() {
  const numbers = new Map();
  const texts = [];
  return {
    number(text) {
      const key = text.replace(/\s+/g, ' ').trim();
      if (!numbers.has(key)) numbers.set(key, texts.push(text));
      return numbers.get(key);
    },
    sections: () => texts.map((text, i) => section(`Text ${i + 1}`, text)).join(''),
  };
}

function list(packages, texts) {
  return packages
    .map(({ name, version, license, url, texts: own }) => {
      const used = [...new Set(own.map(texts.number))].join(', ');
      return `${name} ${version}\n    ${license}. Text ${used}. Source: ${url}\n`;
    })
    .join('');
}

/** The notices of Rust's standard library, which is in every Rust program. They come with the compiler, as HTML. */
function rustLibrary(texts) {
  const sysroot = execFileSync('rustc', ['--print', 'sysroot'], {
    cwd: root,
    encoding: 'utf8',
  }).trim();
  const html = read(path.join(sysroot, 'share/doc/rust/COPYRIGHT-library.html'));
  return plain(
    html
      .replace(/<head>[^]*?<\/head>/, '')
      .replace(/<pre>([^]*?)<\/pre>/g, (_, text) => `Text ${texts.number(plain(text))}`)
  ).replace(/\n\s*\n\s*\n/g, '\n\n');
}

function plain(html) {
  const entities = { lt: '<', gt: '>', quot: '"', apos: "'", amp: '&' };
  return [...html.matchAll(/(?:^|>)([^<]*)/g)]
    .map(([, text]) => text)
    .join('')
    .replace(/&#x([0-9a-f]+);/gi, (_, code) => String.fromCodePoint(parseInt(code, 16)))
    .replace(/&#(\d+);/g, (_, code) => String.fromCodePoint(Number(code)))
    .replace(/&(lt|gt|quot|apos|amp);/g, (_, name) => entities[name]);
}

function section(title, text) {
  const line = '='.repeat(70);
  return `\n${line}\n${title}\n${line}\n\n${text.replace(/^\n+/, '').trimEnd()}\n`;
}

async function main() {
  // Without the new file there is no installer, so a failure can't ship an old one.
  fs.rmSync(OUTPUT, { force: true });
  const packages = [...crates(), ...(await pages())].sort((a, b) => (a.name < b.name ? -1 : 1));
  const problems = [];
  for (const item of packages) {
    try {
      item.texts = collect(item);
    } catch (error) {
      problems.push(error.message);
    }
  }
  if (problems.length) throw new Error(`Licences to look at:\n${problems.join('\n')}`);

  const texts = numbered();
  const parts = [
    'V2OSC is free software under the GNU General Public License version 3. See LICENSE.txt.\n' +
      'It includes the software listed in this file, each under its own licence.\n',
    section('Speech recognition', read(path.join(root, 'VOSK-NOTICES.txt'))),
    section('Installer: NSIS', ownText('nsis.txt')),
    section('Installer: nsis_tauri_utils', ownText('nsis-tauri-utils.txt')),
    section('Rust crates and npm packages in the program', list(packages, texts)),
    section('Rust standard library', rustLibrary(texts)),
    texts.sections(),
  ];
  fs.writeFileSync(OUTPUT, parts.join(''));
  console.log(`${path.basename(OUTPUT)}: ${packages.length} packages`);
}

if (import.meta.main) {
  main().catch((error) => {
    console.error(error.message);
    process.exit(1);
  });
}
