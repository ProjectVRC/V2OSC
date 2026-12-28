import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { catalog } from "../web/catalog.js";

const row = (id, more = {}) => ({ id, name: "", author: "", own: false, sources: [], lastWorn: "", ...more });
function setup(read) {
  const s = { on: true, time: 0, calls: 0 };
  s.catalog = catalog(
    () => (s.calls++, read(s)),
    () => s.on,
    () => s.time,
  );
  return s;
}
test("the catalogue fills in names and details for local avatars only", async () => {
  const s = setup(async () => ({
    avatars: [
      row("a", { name: "Fox", author: "Maker", sources: ["local_favorite"], lastWorn: "2026-12-01T12:00:00+02:00" }),
      row("b", { name: "Other", own: true, lastWorn: "nonsense" }),
      row("gone", { name: "Not here" }),
    ],
  }));
  const local = [{ id: "a", name: "Unnamed" }, { id: "b", name: "Mine" }, { id: "c", name: " " }];
  assert.equal(s.catalog.named(local)[0].name, "Unnamed");
  assert.equal(await s.catalog.refresh(), true);
  assert.deepEqual(s.catalog.named(local).map((a) => a.name), ["Fox", "Mine", " "]);
  assert.equal(local[0].name, "Unnamed");
  assert.deepEqual(s.catalog.extras("a"), {
    author: "Maker",
    lastWorn: "2026-12-01T10:00:00.000Z",
    own: false,
    favorite: true,
  });
  assert.deepEqual(s.catalog.extras("b"), { author: "", lastWorn: "", own: true, favorite: false });
  assert.deepEqual(s.catalog.extras("c"), { author: "", lastWorn: "", own: false, favorite: false });
  assert.match(s.catalog.note(local), /^Read 3 avatars\. 2 of them/);
  s.on = false;
  assert.equal(s.catalog.named(local)[0].name, "Unnamed");
  assert.equal(s.catalog.extras("a").author, "");
  assert.equal(s.catalog.note(local), "");
});
test("it asks at most once a minute, once at a time, and only when allowed", async () => {
  const s = setup(async () => ({ avatars: [] }));
  s.on = false;
  assert.equal(await s.catalog.refresh(), false);
  assert.equal(s.calls, 0);
  s.on = true;
  await Promise.all([s.catalog.refresh(), s.catalog.refresh()]);
  s.time = 59999;
  assert.equal(await s.catalog.refresh(), false);
  assert.equal(s.calls, 1);
  s.time = 60000;
  assert.equal(await s.catalog.refresh(), true);
  assert.equal(s.calls, 2);
});
test("a server that is down leaves a note and keeps what was read", async () => {
  const s = setup(async ({ calls }) => {
    if (calls > 1) throw "VRCXD did not answer";
    return { avatars: [row("a", { name: "Fox" })] };
  });
  await s.catalog.refresh();
  s.time = 60000;
  assert.equal(await s.catalog.refresh(), false);
  assert.equal(s.catalog.note([]), "VRCXD did not answer");
  assert.equal(s.catalog.named([{ id: "a", name: "" }])[0].name, "Fox");
});
test("an answer that comes after the switch went off is dropped", async () => {
  let answer;
  const s = setup(() => new Promise((resolve) => (answer = resolve)));
  const first = s.catalog.refresh();
  assert.equal(s.catalog.note([]), "Reading avatars…");
  s.on = false;
  answer({ avatars: [row("a", { name: "Fox" })] });
  assert.equal(await first, false);
  s.on = true;
  assert.equal(s.catalog.named([{ id: "a", name: "" }])[0].name, "");
  const second = s.catalog.refresh();
  answer({ avatars: [] });
  assert.equal(await second, true);
  assert.equal(s.calls, 2);
});
// Starts the bridge with a saved approval, a server it is now set up for and VRCXD's answer.
let turn = 0;
async function start(settings, origin, answer) {
  const s = { asked: 0, settings, api: null };
  const nodes = {};
  const calls = {
    settings: () => ({ vrcxd: { origin, problem: "" } }),
    profile: ({ value }) => (value ? void (s.settings = structuredClone(value.settings)) : { settings }),
    scan: () => [{ id: "a", name: "Unnamed", params: [], controls: [] }],
    status: () => ({ avatar: "a", generation: 1, values: {} }),
    database: () => ({ rows: { a: { uploaded: "2020", updated: "2021", url: "" } } }),
    vrcxd_avatars: () => (s.asked++, answer()),
  };
  globalThis.window = {
    __TAURI__: { core: { invoke: async (method, args) => calls[method](args) } },
    dispatchEvent: (e) => (s.api = e.detail.api),
  };
  globalThis.document = { querySelector: (id) => (nodes[id] ??= {}) };
  globalThis.localStorage = { getItem: () => null };
  globalThis.navigator.mediaDevices = { enumerateDevices: async () => [] };
  globalThis.fetch = async () => ({
    json: () => JSON.parse(readFileSync(new URL("../web/game-data.json", import.meta.url))),
  });
  await import("../web/bridge.js?vrcxd=" + ++turn);
  return s;
}
const origin = "https://vrcxd.example";
const answer = async () => ({
  avatars: [row("a", { name: "Fox", author: "Maker", lastWorn: "2026-12-01T10:00:00Z" })],
});
test("the bridge only asks VRCXD when told to, and keeps VRCX's dates", async () => {
  const s = await start({ use_vrcxd: true, vrcxdOrigin: origin }, origin, answer);
  await s.api.state();
  assert.equal((await s.api.avatars())[0].name, "Unnamed");
  assert.equal(s.asked, 0);
  const [a] = await s.api.vrcxd_refresh();
  assert.deepEqual(
    [a.name, a.author, a.lastWorn, a.uploaded, a.updated],
    ["Fox", "Maker", "2026-12-01T10:00:00.000Z", "2020", "2021"],
  );
  assert.equal((await s.api.state()).avatar.name, "Fox");
  assert.equal(await s.api.vrcxd_refresh(), null);
  assert.equal(s.asked, 1);
  await s.api.set_setting("use_vrcxd", false);
  assert.equal((await s.api.state()).avatar.name, "Unnamed");
});
test("a changed VRCXD server needs a new approval", async () => {
  const s = await start({ use_vrcxd: true, vrcxdOrigin: "https://old.example" }, origin, answer);
  assert.equal((await s.api.state()).settings.use_vrcxd, false);
  assert.equal(await s.api.vrcxd_refresh(), null);
  assert.equal(s.asked, 0);
  await s.api.set_setting("use_vrcxd", true);
  assert.equal(s.settings.vrcxdOrigin, origin);
  assert.equal((await s.api.vrcxd_refresh()).length, 1);
});
test("a VRCXD server that is down changes nothing but the note", async () => {
  const s = await start({ use_vrcxd: true, vrcxdOrigin: origin }, origin, async () => {
    throw "VRCXD did not answer";
  });
  assert.equal(await s.api.vrcxd_refresh(), null);
  const state = await s.api.state();
  assert.deepEqual([state.notice, state.log.length, state.avatar.name], ["", 0, "Unnamed"]);
  assert.equal(s.api.vrcxd_status().note, "VRCXD did not answer");
});
