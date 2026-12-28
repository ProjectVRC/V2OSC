import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { files, scanner } from './check-private.mjs';

const scan = scanner([
  ['user name', 'Zoë-Tester'],
  ['home folder', 'C:\\Users\\Zoë-Tester'],
]);
const around = (text, encoding) =>
  Buffer.concat([
    Buffer.from([0xff, 0, 7]),
    Buffer.from(text, encoding),
    Buffer.from([0, 0, 0x90]),
  ]);

for (const encoding of ['utf8', 'utf16le']) {
  test(`finds a folder in ${encoding}, however it is written`, () => {
    for (const text of [
      'C:\\Users\\Zoë-Tester\\x.rs',
      'c:\\users\\zoë-tester',
      'C:\\USERS\\ZOË-TESTER',
      'C:/Users/Zoë-Tester/x.rs',
      '{"a":"C:\\\\Users\\\\Zoë-Tester"}',
      'C:\\/Users\\/Zoë-Tester',
      '/c/Users/Zoë-Tester',
    ]) {
      assert.deepEqual(scan(around(text, encoding)), ['user name', 'home folder'], text);
    }
  });

  test(`finds a user name in ${encoding}, but not inside another word`, () => {
    assert.deepEqual(scan(around('by zoë-tester.', encoding)), ['user name']);
    assert.deepEqual(scan(around('zoë-testers', encoding)), []);
  });

  test(`finds real-looking IDs in ${encoding}, but not made-up ones`, () => {
    // Put together here, because CI rejects a real-looking ID in the source.
    const tail = '-89ab-4cde-8f01-23456789abcd';
    for (const kind of ['avtr', 'usr', 'AVTR']) {
      assert.deepEqual(scan(around(`x${kind}_1a2b3c4d${tail}`, encoding)), [
        'real-looking VRChat ID',
      ]);
      assert.deepEqual(scan(around(`x${kind}_00000000${tail}`, encoding)), []);
    }
  });
}

test('leaves out the speech models only', (t) => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'v2osc-test-'));
  t.after(() => fs.rmSync(folder, { recursive: true }));
  for (const name of [
    'model/words.txt',
    'runtime/ggml-base.en.bin',
    'runtime/libvosk.dll',
    'v2osc.exe',
  ]) {
    fs.mkdirSync(path.dirname(path.join(folder, name)), { recursive: true });
    fs.writeFileSync(path.join(folder, name), '');
  }
  const found = files(folder).map((file) => path.relative(folder, file).replaceAll('\\', '/'));
  assert.deepEqual(found.sort(), ['runtime/libvosk.dll', 'v2osc.exe']);
});
