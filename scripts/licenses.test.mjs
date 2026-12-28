import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { collect, compatible, numbered, reviewed } from './licenses.mjs';

const TEXT = 'Permission is hereby granted, free of charge. '.repeat(20);

function made(t, contents, name = 'made-up') {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'v2osc-test-'));
  t.after(() => fs.rmSync(dir, { recursive: true }));
  for (const [file, text] of Object.entries(contents)) {
    fs.mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
    fs.writeFileSync(path.join(dir, file), text);
  }
  return { name, version: '1.0.0', license: 'MIT', dir };
}

test('knows which licences a GPL-3.0 program can include', () => {
  for (const ok of [
    'MIT',
    'MIT/Apache-2.0',
    '(MIT OR Apache-2.0) AND Unicode-3.0',
    'SSPL-1.0 OR ISC',
  ]) {
    assert.equal(compatible(ok), true, ok);
  }
  for (const bad of [
    'GPL-2.0-only',
    'MIT AND SSPL-1.0',
    '(MIT OR ISC) AND BSD-4-Clause',
    '',
    null,
    '(MIT',
  ]) {
    assert.equal(compatible(bad), false, String(bad));
  }
});

test('takes the licences of a package and of code copied into it', (t) => {
  const item = made(t, {
    'LICENSE-MIT': TEXT,
    'src/copied/LICENSE': `${TEXT}2`,
    'src/license.rs': 'fn main() {}',
  });
  assert.deepEqual(collect(item), [TEXT, `${TEXT}2`]);
});

test('stops at a package without a licence text', (t) => {
  assert.throws(() => collect(made(t, { 'README.md': 'MIT' })), /no licence text/);
  assert.throws(() => collect(made(t, { LICENSE: '../LICENSE' })), /no licence text/);
});

test('stops at native code nobody has looked at', (t) => {
  assert.throws(() => collect(made(t, { LICENSE: TEXT, 'src/fast.c': '' })), /native code/);
});

test('stops when a reviewed package has changed its licence', (t) => {
  const item = made(t, {}, 'selectors');
  assert.match(collect({ ...item, license: 'MPL-2.0' })[0], /Mozilla Public License/);
  assert.throws(() => collect(item), /licence changed/);
});

test('has every reviewed text', () => {
  for (const { text } of Object.values(reviewed)) {
    assert.ok(fs.existsSync(path.join(import.meta.dirname, 'licenses', text)), text);
  }
});

test('prints a text once, whatever its line breaks', () => {
  const texts = numbered();
  assert.equal(texts.number('one two'), 1);
  assert.equal(texts.number('three'), 2);
  assert.equal(texts.number('one\n  two\n'), 1);
  assert.equal(texts.sections().match(/three/g).length, 1);
});
