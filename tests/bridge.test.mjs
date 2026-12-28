import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { editor, changes, saveSetup } from "../web/setup.js";
const create = (id, tag = "") => {
  const params = ["Hat", "Coat"].map((name, index) => ({
    param: tag + name,
    key: name,
    index,
    type: "Bool",
    address: "/avatar/parameters/" + name,
  }));
  return {
    id,
    name: id,
    params,
    controls: params.map((p) => ({ ...p, name: p.key, menu: "Clothes", also: [], extra: [] })),
  };
};
test("global presets and shared controls follow VRCFury tags", () => {
  const a = create("a", "VF12_"),
    b = create("b", "VF3_");
  const db = { setups: {}, presets: [], shared: [], menus: {} };
  const v = editor(a, db);
  Object.assign(v.controls[0], { shared: true, name: "Cap", extra: ["VF12_Coat"] });
  saveSetup(db, a, v.controls, [
    { name: "Winter", global: true, also: [], steps: [{ param: "VF12_Hat", value: true }] },
  ]);
  const other = editor(b, db);
  assert.equal(other.controls[0].name, "Cap");
  assert.deepEqual(
    changes(other, other.presets[0].steps).map((p) => p.param),
    ["VF3_Hat", "VF3_Coat"],
  );
  const explicit = changes(other, [...other.presets[0].steps, { param: "VF3_Coat", value: false }]);
  assert.deepEqual(
    explicit.map((p) => [p.param, p.value]),
    [
      ["VF3_Coat", false],
      ["VF3_Hat", true],
    ],
  );
  assert.throws(
    () =>
      changes(other, [
        { param: "VF3_Hat", value: false },
        { param: "VF3_Hat", value: true },
      ]),
    /Conflicting/,
  );
});
test("a saved setup retains data absent from a different avatar", () => {
  const db = { setups: {}, presets: [], shared: [], menus: {} };
  const a = create("a"),
    b = create("b");
  b.params.pop();
  b.controls.pop();
  saveSetup(db, a, a.controls, [
    { name: "Snow", global: true, also: [], steps: [{ param: "Coat", value: true }] },
  ]);
  const v = editor(b, db);
  assert.equal(v.presets[0].elsewhere.length, 1);
  saveSetup(db, b, v.controls, v.presets);
  assert.equal(editor(a, db).presets[0].steps[0].param, "Coat");
});
test("desktop bridge handles commands, automatic presets, manual overrides and chat", async () => {
  const avatar = create("a");
  const hat = avatar.params[0].address,
    afk = "/avatar/parameters/AFK";
  const live = { avatar: "a", generation: 1, values: { [hat]: false, [afk]: false } };
  const packets = [],
    nodes = {},
    profile = {};
  async function invoke(method, args) {
    switch (method) {
      case "python_profile":
        return { importedFrom: "fixture", settings: { theme: "forest" }, aliases: { a: "Fox" } };
      case "rivals":
        assert.equal(args.listening, false);
        return { rival: null };
      case "import_profile":
        assert.equal(args.first, true);
        Object.assign(profile, args.value);
        return;
      case "settings":
      case "database":
        return {};
      case "profile":
        if (args.value) Object.assign(profile, structuredClone(args.value));
        return profile;
      case "scan":
        return [avatar];
      case "status":
        return structuredClone(live);
      case "send":
        return args.updates.map((p) => {
          const value = live.values[p.address];
          packets.push(p);
          live.values[p.address] = p.value;
          return { ...p, value, expected: p.value };
        });
      case "game":
        packets.push(args);
        return;
      default:
        throw Error(method);
    }
  }
  let api;
  globalThis.window = {
    __TAURI__: { core: { invoke } },
    dispatchEvent: (e) => {
      api = e.detail.api;
    },
  };
  globalThis.document = { querySelector: (id) => (nodes[id] ??= {}) };
  globalThis.localStorage = { getItem: () => null };
  globalThis.navigator.mediaDevices = { enumerateDevices: async () => [] };
  globalThis.fetch = async () => ({
    json: () => JSON.parse(readFileSync(new URL("../web/game-data.json", import.meta.url))),
  });
  await import("../web/bridge.js");
  const type = async (value) => {
    nodes["#phrase"] = { value };
    nodes["#typed"].onsubmit({ preventDefault() {} });
    await new Promise((resolve) => setImmediate(resolve));
  };
  assert.equal((await api.state()).settings.theme, "forest");
  const v = await api.editor("a");
  v.controls[0].also = ["cap"];
  await api.save("a", v.controls, [
    { name: "Summer", also: [], steps: [{ param: "Hat", value: true }] },
  ]);
  await type("computer cap on");
  assert.equal(packets.at(-1).value, true);
  await type("computer undo");
  assert.equal(packets.at(-1).value, false);
  await api.set_auto("afk", "Summer", "", true);
  live.values[afk] = true;
  await api.state();
  assert.equal(live.values[hat], true);
  live.values[afk] = false;
  await api.state();
  assert.equal(live.values[hat], false);
  live.values[afk] = true;
  await api.state();
  await api.press("a", "Hat", true);
  live.values[afk] = false;
  await api.state();
  assert.equal(live.values[hat], true);
  await api.save_chat([{ say: "hi", text: "Hello!" }], false);
  await type("computer say hi");
  assert.equal(packets.at(-1).value, "Hello!");
  await type("computer zoom fifty");
  assert.equal(packets.at(-1).addr, "/usercamera/Zoom");
  assert.equal(packets.at(-1).value, 50);
  const count = packets.length;
  await type("computer jump");
  assert.equal(packets.length, count);
  await api.set_group("moves", true);
  await type("computer jump");
  assert.equal(packets.at(-1).addr, "/input/Jump");
  assert.equal(profile.game.groups.moves, true);
  await api.pick_start("a", [hat]);
  live.values[hat] = false;
  await api.state();
  assert.deepEqual(await api.pick_read("a"), [hat]);
});
import { defaults } from "../web/names.js";
import { normalize } from "../web/commands.js";
test("automatic labels disambiguate menu paths, numbers and opposite toggles", () => {
  const rows = [
    ["Left › Arm", "Toggle"],
    ["Right › Arm", "Toggle"],
    ["Other", "Pocket"],
    ["Other", "Pocket"],
    ["Other", "Sword"],
    ["Other", "Sword Enabled"],
    ["Other", "Face Disabled"],
    ["Main", "Is Enable"],
    ["Hats", "Off"],
    ["Hats", "Enable"],
  ];
  const controls = defaults({ controls: rows.map(([menu, name]) => ({ menu, name })) });
  assert.deepEqual(
    controls.map((c) => c.name),
    [
      "Left Arm",
      "Right Arm",
      "Pocket",
      "Pocket 2",
      "Sword",
      "Sword Enabled",
      "Face",
      "Is Enable",
      "Off",
      "Hats",
    ],
  );
  assert.equal(controls[6].inverted, true);
});
test("Python auto labels, shared aliases and manual renames survive a save", () => {
  const a = create("a", "VF9_");
  a.controls[0].name = "Hat Disabled";
  const db = {
    menus: { Clothes: "Outfit" },
    renames: { Hat: "Top" },
    shared: [],
    presets: [],
    setups: {
      a: {
        controls: [{ name: "Hat Disabled", auto: true, param: "VF1_Hat", also: ["cap"] }],
        presets: [],
      },
    },
  };
  const v = editor(a, db);
  assert.equal(v.controls[0].name, "Top");
  assert.equal(v.controls[0].menu, "Outfit");
  assert.deepEqual(v.controls[0].also, ["cap"]);
  assert.equal(changes(v, [{ param: "VF9_Hat", value: true }])[0].value, false);
  v.controls[0].name = "Beanie";
  saveSetup(db, a, v.controls, []);
  assert.equal(editor(create("b", "VF2_"), db).controls[0].name, "Beanie");
});
test("transcribed heights and percentages", () => {
  assert.equal(normalize("Computer, size 1.78."), "computer size one seventy eight");
  assert.equal(normalize("computer size 178"), "computer size one seventy eight");
  assert.equal(normalize("computer size .25"), "computer size zero point two five");
});
import { retriedCommand } from "../web/retry.js";
test("Whisper retries require a wake word and reject opposite or ambiguous commands", () => {
  const choices = new Set([
    "unlock",
    "pose radial",
    "glasses on",
    "glasses off",
    "zoom fifteen",
    "cap",
    "cats",
  ]);
  assert.equal(retriedCommand("Computor, pose radials", "computer", choices), "pose radial");
  assert.equal(retriedCommand("Cor tana, unlock", "cortana", choices), "unlock");
  for (const s of [
    "unlock",
    "i love this computer unlock",
    "computer relock",
    "computer glasses of",
    "computer zoom fifty",
    "computer don't unlock",
  ]) {
    assert.equal(choices.has(retriedCommand(s, "computer", choices)), false);
  }
});
