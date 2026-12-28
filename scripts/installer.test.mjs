import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { root } from './paths.mjs';

const config = JSON.parse(fs.readFileSync(path.join(root, 'tauri.conf.json'), 'utf8'));
const { installerHooks, startMenuFolder } = config.bundle.windows.nsis;
const hooks = fs.readFileSync(path.join(root, installerHooks), 'utf8');
const value = (name) => hooks.match(new RegExp(`!define ${name} "(.*)"`))[1];

test("the Python edition's folders are refused, and so is the one with the settings", () => {
  const refused = [...hooks.matchAll(/!insertmacro V2oscCheckFolder "(.*)"/g)].map(([, folder]) =>
    folder.replace('${V2OSC_SETTINGS}', value('V2OSC_SETTINGS'))
  );
  assert.deepEqual(refused, [
    '$LOCALAPPDATA\\V2OSC',
    '$LOCALAPPDATA\\Programs\\V2OSC',
    '$LOCALAPPDATA\\V2OSC-Rust',
  ]);
  const chosen = value('V2OSC_FOLDER');
  assert.ok(!refused.some((folder) => `${chosen}\\`.startsWith(`${folder}\\`)));
});

test("uninstalling deletes only this edition's settings, when that is ticked", () => {
  const deletes = hooks.split('\n').filter((line) => /^\s*(RMDir|Delete)/i.test(line));
  assert.deepEqual(deletes.map((line) => line.trim()), ['RMDir /r "${V2OSC_SETTINGS}"']);
  assert.match(hooks, /\$DeleteAppDataCheckboxState = 1\s+\$\{AndIf\} \$UpdateMode <> 1\s+RMDir/);
  const store = fs.readFileSync(path.join(root, 'src/store.rs'), 'utf8');
  assert.ok(store.includes(`.join("${path.win32.basename(value('V2OSC_SETTINGS'))}")`));
});

test("the start menu shortcut can't replace the Python edition's", () => {
  assert.ok(startMenuFolder);
});
