import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const profile = { settings: { use_vrcx: true, vrcx_path: "C:/old.sqlite3" } };
const found = { path: "C:/old.sqlite3", rows: {}, installed: true, problem: "" };
let scanned = [],
  live = { avatar: "", generation: 1, values: {} };
let status = async () => found,
  pick,
  saveError = "",
  saves = 0,
  api;
async function invoke(method, args) {
  switch (method) {
    case "settings":
      return {};
    case "profile":
      if (!args.value) return structuredClone(profile);
      if (saveError) throw saveError;
      saves++;
      Object.assign(profile, structuredClone(args.value));
      return;
    case "scan":
      return scanned;
    case "status":
      return structuredClone(live);
    case "thumbnail":
      return args.url;
    case "rivals":
      return { rival: "" };
    case "database":
      return args.choose ? pick() : status();
    default:
      throw Error(method);
  }
}
globalThis.window = {
  __TAURI__: { core: { invoke } },
  dispatchEvent: (e) => {
    api = e.detail.api;
  },
};
const nodes = {};
globalThis.document = { querySelector: (id) => (nodes[id] ??= {}) };
globalThis.localStorage = { getItem: () => null };
globalThis.navigator.mediaDevices = { enumerateDevices: async () => [] };
globalThis.fetch = async () => ({
  json: () => JSON.parse(readFileSync(new URL("../web/game-data.json", import.meta.url))),
});
await import("../web/bridge.js");

test("a failed or cancelled pick keeps the old VRCX database", async () => {
  pick = async () => {
    throw "That file isn't a database. Nothing was changed.";
  };
  assert.equal(await api.choose_vrcx(false), "That file isn't a database. Nothing was changed.");
  pick = async () => null;
  assert.equal(await api.choose_vrcx(false), null);
  assert.equal(saves, 0);
  pick = async () => "C:/new.sqlite3";
  saveError = "disk full";
  assert.match(await api.choose_vrcx(false), /disk full/);
  assert.match(await api.choose_vrcx(true), /disk full/);
  saveError = "";
  assert.equal((await api.state()).settings.vrcx_path, "C:/old.sqlite3");
  assert.equal(profile.settings.vrcx_path, "C:/old.sqlite3");
});
test("only one file dialog opens at a time", async () => {
  let close,
    opened = 0;
  pick = () => {
    opened++;
    return new Promise((resolve) => (close = resolve));
  };
  const first = api.choose_vrcx(false);
  assert.equal(await api.choose_vrcx(false), null);
  close(null);
  await first;
  assert.equal(opened, 1);
});
test("a good pick is saved, and Find automatically forgets it", async () => {
  pick = async () => "C:/new.sqlite3";
  assert.equal(await api.choose_vrcx(false), "");
  assert.equal(profile.settings.vrcx_path, "C:/new.sqlite3");
  assert.equal((await api.vrcx_status()).chosen, true);
  pick = async () => assert.fail("no dialog");
  status = async () => ({ path: null, rows: {}, installed: false, problem: "" });
  assert.equal(await api.choose_vrcx(true), "");
  assert.equal(profile.settings.vrcx_path, "");
  assert.equal((await api.vrcx_status()).chosen, false);
});
test("a slow old answer doesn't replace a newer one", async () => {
  let finish;
  status = () => new Promise((resolve) => (finish = resolve));
  const slow = api.avatars();
  await new Promise((resolve) => setImmediate(resolve));
  status = async () => ({ path: null, rows: {}, installed: true, problem: "" });
  await api.set_setting("use_vrcx", false);
  finish(found);
  await slow;
  assert.equal((await api.vrcx_status()).path, null);
  await api.set_setting("use_vrcx", true);
});
test("the VRCX text says what is known", async () => {
  const text = async (on, value) => {
    status = async () => value;
    await api.set_setting("use_vrcx", !on);
    await api.set_setting("use_vrcx", on);
    return (await api.vrcx_status()).text;
  };
  const none = { path: null, rows: {}, problem: "" };
  assert.equal(await text(false, { ...none, installed: true }), "VRCX is on this PC.");
  assert.match(await text(false, { ...none, installed: false }), /^VRCX wasn't found/);
  assert.match(await text(true, { ...none, installed: true }), /its database wasn't found/);
  assert.equal(await text(true, found), "VRCX database: C:/old.sqlite3");
});
test("an avatar first seen while running gets its VRCX details", async () => {
  const id = "avtr_new",
    url = "https://api.vrchat.cloud/new.png";
  let reads = 0;
  status = async () => {
    reads++;
    return { ...found, rows: scanned.length ? { [id]: { url } } : {} };
  };
  await api.set_setting("use_vrcx", false);
  await api.set_setting("use_vrcx", true);
  reads = 0;
  scanned = [{ id, name: "New", params: [], controls: [] }];
  live = { avatar: id, generation: 2, values: {} };
  await api.state();
  assert.equal(reads, 1);
  assert.equal(await api.picture(id), url);
  await api.state();
  assert.equal(reads, 1);
});
