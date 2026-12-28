import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { exportSetup, readSetup, mergeSetup } from "../web/portable.js";
import { editor, changes, saveSetup } from "../web/setup.js";

const A = "avtr_aaaaaaaa-0000",
  B = "avtr_bbbbbbbb-0000";
const scan = (id, tag, names = ["Hat", "Coat", "Glow:Float", "Style:Int"]) => {
  const params = names.map((entry, index) => {
    const [key, type = "Bool"] = entry.split(":");
    return { param: tag + key, key, index, type, label: "Clothes › " + key, address: "/avatar/parameters/" + tag + key };
  });
  const more = { menu: "Clothes", menu_was: "Clothes", inverted: false, main: false, use: true };
  const controls = params.map((p) => ({ ...p, ...more, name: p.key, also: [], extra: [], custom: false, removed: false }));
  return { id, name: id, params, controls };
};
const a = scan(A, "VF12_"),
  b = scan(B, "VF3_");
const empty = () => ({ aliases: {}, menus: {}, renames: {}, shared: [], presets: [], setups: {} });
// Built the way the app does it, by saving editors.
function sample() {
  const db = { ...empty(), aliases: { [A]: "Fox, red fox", [B]: "" }, menus: { Clothes: "Outfit", Gone: "" } };
  let v = editor(a, db);
  Object.assign(v.controls[0], { name: "Cap", also: ["beanie"], extra: ["VF12_Coat"], inverted: true });
  Object.assign(v.controls[1], { shared: true, name: "Jacket", use: false });
  v.controls[3].removed = true;
  v.controls.reverse();
  const steps = [
    { param: "VF12_Hat", value: true },
    { param: "VF12_Glow", value: 1 / 3 },
  ];
  saveSetup(db, a, v.controls, [
    { name: "Winter", global: true, also: ["snow"], steps },
    { name: "Style two", also: [], steps: [{ param: "VF12_Style", value: 2, int: true }] },
    { name: "Style two", also: [], steps: [{ param: "VF12_Style", value: 3, int: true }] },
  ]);
  v = editor(b, db);
  v.controls.find((c) => c.key === "Hat").name = "Crown";
  saveSetup(db, b, v.controls, [...v.presets, { name: "Bright", also: [], steps: [{ param: "VF3_Glow", value: 1 }] }]);
  return db;
}
const file = (db, avatar) => readSetup(JSON.stringify(exportSetup(db, avatar).file));
const merge = (db, f, mode = "keep") => mergeSetup(db, f, mode);
const views = (db) =>
  [a, b].map((avatar) => {
    const v = editor(avatar, db);
    // The app works these out again each time an avatar is opened.
    for (const p of v.presets) for (const s of p.steps) delete s.source;
    return v;
  });

test("a round trip into an empty profile loses nothing", () => {
  const db = sample(),
    before = structuredClone(db);
  const f = file(db);
  assert.equal(exportSetup(db).left, 0);
  const { db: copy, summary } = merge(empty(), f);
  assert.deepEqual(file(copy), f);
  assert.deepEqual(views(copy), views(db));
  assert.equal(copy.aliases[A], "Fox, red fox");
  assert.equal(copy.setups[A].presets.length, 2);
  assert.equal(summary.conflicts, 0);
  assert.equal(summary.avatars, 2);
  assert.deepEqual(db, before);
  // The untouched original sees nothing new either.
  assert.equal(merge(db, f, "replace").summary.changed, 0);
});
test("a profile from the Python app keeps its missing flags", () => {
  const db = empty();
  db.setups[A] = {
    controls: [
      { param: "VF9_Hat", name: "Hat", also: [], extra: ["Coat"], shared: false, use: true, menu: "Clothes" },
      { param: "VF9_Coat", name: "Coat", also: [], extra: [], chosen: true, use: true },
      { param: "VF9_Style", name: "Coat", also: [], extra: [], custom: true, use: true },
    ],
    presets: [{ name: "Old", also: [], steps: [{ param: "Hat", name: null, int: false, value: true }], global: false }],
    order: [],
    slots: [],
  };
  const { db: copy } = merge(empty(), file(db));
  const plain = (d) => editor(a, d).controls.map(({ chosen, shared, ...c }) => c);
  assert.deepEqual(plain(copy), plain(db));
  assert.deepEqual(file(copy), file(db));
});
test("the example in the documentation is valid", () => {
  const page = readFileSync(new URL("../docs/portable-format.md", import.meta.url), "utf8");
  const example = page.match(/```json\r?\n([\s\S]*?)```/)[1];
  const f = readSetup(example);
  assert.deepEqual(f, JSON.parse(example));
  const { db } = merge(empty(), f);
  assert.deepEqual(file(db), { ...f, avatars: { ...f.avatars } });
});

test("importing twice changes nothing the second time", () => {
  const f = file(sample());
  const mine = { ...empty(), aliases: { [B]: "fox" }, menus: { Clothes: "Wardrobe" } };
  const v = editor(a, mine);
  Object.assign(v.controls[0], { name: "Bonnet", also: ["mine"] });
  saveSetup(mine, a, v.controls, [
    { name: "winter!", global: true, also: [], steps: [{ param: "VF12_Hat", value: false }] },
    { name: "Style two", also: [], steps: [{ param: "VF12_Style", value: 9, int: true }] },
  ]);
  for (const mode of ["keep", "replace"]) {
    const once = merge(mine, f, mode);
    assert.ok(once.summary.changed > 0);
    const twice = merge(once.db, f, mode);
    assert.equal(twice.summary.changed, 0, mode);
    assert.deepEqual(twice.db, once.db, mode);
    // Whatever was kept is still reported.
    assert.equal(twice.summary.conflicts, mode === "keep" ? once.summary.conflicts : 0);
  }
});
test("keep leaves yours alone and replace takes the file's", () => {
  const f = file(sample());
  const mine = { ...empty(), aliases: { [A]: "vixen", [B]: "fox, bat" }, menus: { Clothes: "Wardrobe" }, renames: { Hat: "Lid" } };
  const v = editor(a, mine);
  Object.assign(v.controls[0], { name: "Bonnet" });
  saveSetup(mine, a, v.controls, [
    { name: "WINTER", global: true, also: [], steps: [{ param: "VF12_Hat", value: false }] },
    { name: "Mine only", also: [], steps: [{ param: "VF12_Hat", value: false }] },
  ]);
  const before = structuredClone(mine);
  const hat = (db) => db.setups[A].controls.find((c) => c.param === "VF12_Hat");

  const keep = merge(mine, f);
  assert.deepEqual(mine, before);
  assert.equal(keep.db.aliases[A], "vixen, red fox");
  assert.equal(keep.db.aliases[B], "fox, bat");
  assert.equal(keep.db.menus.Clothes, "Wardrobe");
  assert.equal(keep.db.renames.Hat, "Bonnet");
  assert.equal(hat(keep.db).name, "Bonnet");
  assert.equal(keep.db.presets.length, 1);
  assert.equal(keep.db.presets[0].name, "WINTER");
  // Style was saved but never changed, so the file's removal is new rather than a conflict.
  assert.equal(keep.db.setups[A].controls.find((c) => c.param === "VF12_Style").removed, true);
  assert.deepEqual(keep.db.setups[A].order, mine.setups[A].order);
  assert.deepEqual(keep.summary.counts, {
    aliases: { added: 1, conflicts: 1 },
    menus: { added: 0, conflicts: 1 },
    renames: { added: Object.keys(f.renames).length - 1, conflicts: 1 },
    controls: keep.summary.counts.controls,
    presets: { added: 3, conflicts: 1 },
    layouts: { added: 1, conflicts: 1 },
  });
  // The hat of A, and B's name for a hat you call Bonnet everywhere.
  assert.equal(keep.summary.counts.controls.conflicts, 2);

  const replace = merge(mine, f, "replace");
  assert.deepEqual(mine, before);
  assert.equal(replace.db.aliases[A], "vixen, Fox, red fox");
  assert.equal(replace.db.aliases[B], "bat");
  assert.equal(replace.db.menus.Clothes, "Outfit");
  assert.equal(hat(replace.db).name, "Cap");
  assert.equal(replace.db.presets.length, 1);
  assert.equal(replace.db.presets[0].name, "Winter");
  assert.ok(replace.db.setups[A].presets.some((p) => p.name === "Mine only"));
  assert.deepEqual(replace.summary.counts, keep.summary.counts);
});
test("VRCFury tags do not hide a match, and tags that matter are kept apart", () => {
  const db = sample();
  const f = file(db);
  // The same avatar after another upload, saved with your own name for the hat.
  const again = scan(A, "VF77_");
  const mine = empty();
  const v = editor(again, mine);
  v.controls[0].name = "Bonnet";
  saveSetup(mine, again, v.controls, []);
  const { db: next } = merge(mine, f, "replace");
  const hats = next.setups[A].controls.filter((c) => c.param.endsWith("Hat"));
  assert.deepEqual(hats.map((c) => [c.param, c.name]), [["VF77_Hat", "Cap"]]);
  assert.deepEqual(
    changes(editor(again, next), [{ param: "VF77_Hat", value: true }]).map((p) => p.param),
    ["VF77_Hat", "VF77_Coat"],
  );
  // The shared preset reaches another avatar through the name without the tag.
  const other = editor(b, merge(empty(), f).db);
  assert.equal(other.presets.find((p) => p.name === "Winter").steps[0].param, "VF3_Hat");

  const twins = (names) => {
    const d = empty();
    d.setups[A] = { controls: names.map((name, i) => ({ param: `VF_aaaaaaa${i}_Pocket`, name, also: [], extra: [] })) };
    return d;
  };
  const merged = merge(twins(["Mine", "Also mine"]), file(twins(["One", "Two"])), "replace").db;
  assert.deepEqual(merged.setups[A].controls.map((c) => c.name), ["One", "Two"]);
});
test("a control for all avatars does not override one you changed", () => {
  const f = readSetup(
    JSON.stringify({ format: "v2osc-setup", version: 1, controls: [{ param: "VF1_Hat", type: "Bool", name: "Lid" }] }),
  );
  const mine = empty();
  const v = editor(a, mine);
  saveSetup(mine, a, v.controls, []);
  assert.equal(merge(mine, f).db.shared.length, 1);
  v.controls[0].also = ["mine"];
  saveSetup(mine, a, v.controls, []);
  const kept = merge(mine, f);
  assert.equal(kept.db.shared.length, 0);
  assert.equal(kept.summary.conflicts, 1);
  assert.equal(editor(a, merge(mine, f, "replace").db).controls[0].name, "Lid");
});
test("an imported preset never takes a name an Automatic rule runs", () => {
  const f = file(sample());
  const rule = (start) => ({ ...empty(), game: { auto: { afk: { start, end: "", restore: true } } } });
  for (const mode of ["keep", "replace"]) {
    const { db, summary } = merge(rule("winter"), f, mode);
    assert.equal(db.presets.length, 0);
    assert.equal(summary.automatic, 1);
    assert.deepEqual(db.game, rule("winter").game);
  }
  // Names normalize cannot read all look alike to a rule.
  const foreign = readSetup(
    JSON.stringify({
      format: "v2osc-setup",
      version: 1,
      presets: [{ name: "冬", steps: [{ param: "Hat", type: "Bool", value: true }] }],
    }),
  );
  assert.equal(merge(rule("夏"), foreign, "replace").db.presets.length, 0);
  // Your own preset stays as it is, and an identical one is no news.
  const mine = { ...sample(), game: rule("winter").game };
  assert.equal(merge(mine, f, "replace").summary.automatic, 0);
});

test("an export has no private fields", () => {
  const db = sample();
  const secret = "PRIVATE";
  Object.assign(db, {
    importedFrom: "C:/" + secret,
    previous: "avtr_" + secret,
    settings: {
      wake: secret,
      mic: secret,
      speaker: secret,
      vrcx_path: secret,
      sttOrigin: secret,
      ttsOrigin: secret,
      vrcxdOrigin: secret,
      token: secret,
    },
    game: {
      height: 1.2345,
      chat: [{ say: secret, text: secret }],
      announce: { on: true, nickname: secret },
      auto: { afk: { start: secret, end: secret } },
      groups: { [secret]: true },
    },
    future: secret,
  });
  db.setups[A].note = secret;
  db.setups[A].controls[0].note = db.shared[0].note = db.presets[0].note = secret;
  db.presets[0].steps[0].note = db.presets[0].steps[0].source = secret;
  for (const avatar of [null, a]) {
    const { file: f, left } = exportSetup(db, avatar);
    const text = JSON.stringify(f);
    assert.equal(left, 0);
    assert.ok(!text.includes(secret) && !text.includes("1.2345") && !text.includes("address"));
    assert.deepEqual(Object.keys(f), ["format", "version", "aliases", "menus", "renames", "controls", "presets", "avatars"]);
  }
});
test("one avatar's export has only what it uses", () => {
  const db = sample();
  db.renames.Wings = "Flaps";
  db.menus.Wings = "Flaps";
  db.shared.push({ param: "Wings", type: "Bool", name: "Flaps", also: [], extra: [] });
  db.presets.unshift({ name: "Fly", global: true, also: [], steps: [{ param: "Wings", value: true }] });
  const f = file(db, b);
  assert.deepEqual(Object.keys(f.avatars), [B]);
  assert.deepEqual(f.aliases, {});
  assert.deepEqual(f.menus, { Clothes: "Outfit" });
  assert.ok(!("Wings" in f.renames));
  assert.deepEqual(f.controls.map((c) => c.name), ["Jacket"]);
  assert.deepEqual(f.presets.map((p) => p.name), ["Winter"]);
  const [, theirs] = views(merge(empty(), f).db);
  assert.deepEqual(theirs.controls, views(db)[1].controls);
  assert.deepEqual(theirs.presets.map((p) => p.name).sort(), ["Bright", "Winter"]);
});
test("entries that could not be imported again are left out and counted", () => {
  const db = sample();
  db.presets.push({ name: "Half", global: true, also: [], steps: [{ param: "Style", int: true, value: 2.5 }] });
  db.aliases.nonsense = "x";
  db.renames["constructor"] = "x";
  const { file: f, left } = exportSetup(db);
  assert.equal(left, 3);
  assert.deepEqual(f, exportSetup(sample()).file);
});

const valid = () => ({
  format: "v2osc-setup",
  version: 1,
  aliases: { [A]: ["fox"] },
  menus: { Clothes: "Outfit" },
  renames: { Hat: "Cap" },
  controls: [{ param: "Hat", type: "Bool", name: "Cap", aliases: [], links: ["Coat"], menu: "Clothes" }],
  presets: [{ name: "Winter", aliases: [], steps: [{ param: "Hat", type: "Bool", value: true }] }],
  avatars: { [A]: { controls: [], presets: [], order: ["Hat"], slots: ["shared"] } },
});
test("unknown fields are ignored and sections are optional", () => {
  const f = valid();
  f.settings = { wake: "x" };
  f.presets[0].future = f.presets[0].steps[0].address = f.controls[0].future = f.avatars[A].future = 1;
  assert.deepEqual(readSetup(JSON.stringify(f)), readSetup(JSON.stringify(valid())));
  const twice = valid();
  twice.controls.push({ ...twice.controls[0], name: "Never shown" });
  assert.deepEqual(readSetup(JSON.stringify(twice)), readSetup(JSON.stringify(valid())));
  const bare = readSetup('{"format":"v2osc-setup","version":1}');
  assert.equal(merge(empty(), bare).summary.changed, 0);
});
test("every kind of bad file is refused with a reason", () => {
  const long = "x".repeat(501);
  const one = (value, type) => (f) => Object.assign(f.presets[0].steps[0], { value, type });
  const cases = [
    [(f) => (f.format = "other"), /not a V2OSC setup/],
    [(f) => delete f.version, /no valid version/],
    [(f) => (f.version = "1"), /no valid version/],
    [(f) => (f.version = 0), /no valid version/],
    [(f) => (f.version = 2), /newer V2OSC/],
    [(f) => (f.aliases = []), /aliases must be an object/],
    [(f) => (f.aliases = { "avtr_../x": ["a"] }), /not an avatar ID/],
    [(f) => (f.aliases = { avtr_: ["a"] }), /not an avatar ID/],
    [(f) => (f.aliases[A] = "fox"), /must be a list/],
    [(f) => (f.aliases[A] = ["a,b"]), /has a comma/],
    [(f) => (f.aliases[A] = [" "]), /is empty/],
    [(f) => (f.aliases[A] = Array(201).fill("a")), /more than 200/],
    [(f) => (f.menus.Other = "x"), /menu Other/],
    [(f) => (f.menus.Clothes = "Other"), /menu Other/],
    [(f) => (f.menus.Clothes = 5), /menus\.Clothes must be text/],
    [(f) => (f.renames.Hat = ""), /is empty/],
    [(f) => (f.renames.Hat = long), /longer than 200/],
    [(f) => (f.renames.constructor = "x"), /not an allowed name/],
    [(f) => (f.menus.prototype = "x"), /not an allowed name/],
    [(f) => (f.controls = {}), /controls must be a list/],
    [(f) => (f.controls = [null]), /controls\[0\] must be an object/],
    [(f) => delete f.controls[0].param, /controls\[0\]\.param must be text/],
    [(f) => (f.controls[0].param = long), /longer than 500/],
    [(f) => delete f.controls[0].name, /name must be text/],
    [(f) => (f.controls[0].type = "String"), /Bool, Int or Float/],
    [(f) => (f.controls[0].voice = 1), /voice must be true or false/],
    [(f) => (f.controls[0].links = [1]), /links\[0\] must be text/],
    [(f) => (f.controls[0].aliases = [{}]), /aliases\[0\] must be text/],
    [(f) => (f.controls = Array(10001).fill(f.controls[0])), /more than 10000/],
    [(f) => (f.presets[0].name = " "), /presets\[0\]\.name is empty/],
    [(f) => (f.presets[0].steps = []), /steps is empty/],
    [(f) => (f.presets = Array(2001).fill(f.presets[0])), /more than 2000/],
    [one(1, "Bool"), /true or false/],
    [one(256, "Int"), /0 to 255/],
    [one(-1, "Int"), /0 to 255/],
    [one(1.5, "Int"), /0 to 255/],
    [one(1.01, "Float"), /0 to 1/],
    [one(null, "Float"), /0 to 1/],
    [one("1", "Float"), /0 to 1/],
    [one(true, undefined), /Bool, Int or Float/],
    [(f) => (f.avatars.x = {}), /not an avatar ID/],
    [(f) => (f.avatars[A] = null), /must be an object/],
    [(f) => (f.avatars[A].order = [1]), /order\[0\] must be text/],
    [(f) => (f.avatars[A].slots = [true]), /own or shared/],
  ];
  for (const [damage, reason] of cases) {
    const f = valid();
    damage(f);
    assert.throws(() => readSetup(JSON.stringify(f)), reason, String(damage));
  }
  const proto = JSON.stringify(valid()).replace('"menus":{', '"menus":{"__proto__":"x",');
  assert.throws(() => readSetup(proto), /not an allowed name/);
  for (const raw of ["", "{", "null", "[]", "5", "[".repeat(200000)])
    assert.throws(() => readSetup(raw), /not valid JSON|not a V2OSC setup/);
  assert.equal({}.x, undefined);
});

test("the bridge asks first, backs up and puts everything back when saving fails", async () => {
  const profile = { ...sample(), settings: {}, aliases: {} };
  const older = { ["alias:" + A]: "vixen" };
  let chosen = null,
    broken = false,
    api,
    exported;
  const calls = [];
  async function invoke(method, args) {
    calls.push(method);
    switch (method) {
      case "settings":
      case "database":
        return {};
      case "rivals":
        return { rival: null };
      case "profile":
        return structuredClone(profile);
      case "scan":
        return structuredClone([a, b]);
      case "status":
        return { avatar: A, generation: 1, values: {} };
      case "offline":
        return null;
      case "portable_export":
        exported = args.text;
        return "C:/v2osc-setup.json";
      case "portable_import":
        return chosen;
      case "portable_apply":
        if (broken) throw "disk full";
        Object.assign(profile, structuredClone(args.value));
        return "before-setup-import-x.json";
      default:
        throw Error(method);
    }
  }
  globalThis.window = {
    __TAURI__: { core: { invoke } },
    dispatchEvent: (e) => (api = e.detail.api),
  };
  const nodes = {};
  globalThis.document = { querySelector: (id) => (nodes[id] ??= {}) };
  globalThis.localStorage = Object.assign(
    Object.create({
      getItem(key) {
        return this[key] ?? null;
      },
    }),
    older,
  );
  globalThis.navigator.mediaDevices = { enumerateDevices: async () => [] };
  globalThis.fetch = async () => ({
    json: () => JSON.parse(readFileSync(new URL("../web/game-data.json", import.meta.url))),
  });
  await import("../web/bridge.js");

  assert.match(await api.export_setup(""), /Saved C:/);
  assert.deepEqual(JSON.parse(exported).aliases, { [A]: ["vixen"] });
  await assert.rejects(api.export_setup("avtr_gone"), /can't be read/);
  assert.equal(await api.read_setup(), null);
  chosen = "{}";
  await assert.rejects(api.read_setup(), /not a V2OSC setup/);

  const f = valid();
  f.renames = { Hat: "Lid" };
  f.menus = { Tail: "Back" };
  chosen = JSON.stringify(f);
  const before = JSON.stringify(await api.editor(A));
  const names = async () => (await api.avatars()).map((x) => x.voice);
  const found = await api.read_setup();
  assert.ok(found.summary.added && found.summary.conflicts);
  assert.ok(!calls.includes("portable_apply"));
  broken = true;
  await assert.rejects(api.apply_setup(found.file, "replace"), /disk full/);
  assert.equal(JSON.stringify(await api.editor(A)), before);
  assert.deepEqual(await names(), ["vixen", ""]);
  await api.export_setup("");
  assert.deepEqual(JSON.parse(exported), exportSetup({ ...sample(), aliases: { [A]: "vixen" } }).file);

  broken = false;
  // Listening at the time. Starting for real needs a microphone, so only the switch matters here.
  await api.set_setting("listening", true).catch(() => {});
  assert.equal((await api.state()).settings.listening, true);
  const done = await api.apply_setup(found.file, "keep");
  assert.equal(done.paused, true);
  assert.equal((await api.state()).settings.listening, false);
  assert.equal(done.backup, "before-setup-import-x.json");
  assert.equal(profile.menus.Tail, "Back");
  assert.equal(profile.aliases[A], "vixen, fox");
  const count = calls.length;
  assert.equal((await api.apply_setup(found.file, "keep")).backup, null);
  assert.equal(calls.length, count);
  // The app's own commands are refused here too, with the group switched off or on.
  chosen = JSON.stringify({ ...valid(), presets: [{ name: "Jump", aliases: [], steps: valid().presets[0].steps }] });
  assert.equal((await api.read_setup()).summary.reserved, 1);
});
test("text from a file reaches the page only as text", () => {
  const app = readFileSync(new URL("../web/app.js", import.meta.url), "utf8");
  const part = app.slice(app.indexOf("function setupCard"), app.indexOf("async function permissionsPage"));
  assert.ok(part.includes("importSetup") && !/innerHTML|insertAdjacent|outerHTML/.test(part));
  assert.equal(app.match(/innerHTML/g).length, 1);
});
test("the import dialog asks, applies the chosen mode and reloads only after a change", async () => {
  const app = readFileSync(new URL("../web/app.js", import.meta.url), "utf8");
  const part = app.slice(app.indexOf("function setupCard"), app.indexOf("async function permissionsPage"));
  const el = (tag, props = {}, ...kids) => ({
    tag,
    ...props,
    kids: kids.filter(Boolean),
    replaceChildren(...next) {
      this.kids = next.filter(Boolean);
    },
    remove() {},
    showModal() {},
    close() {
      this.onclose();
    },
  });
  const options = (list) => list.map(([value, textContent]) => el("option", { value, textContent }));
  const open = (summary, apply, dirty = false) => {
    let box,
      reloads = 0;
    const api = { apply_setup: apply };
    const document = { body: { append: (b) => (box = b) } };
    const run = Function("el", "muted", "options", "api", "dirty", "document", "location", part + "return importSetup;");
    const show = run(el, (textContent) => el("span", { textContent }), options, api, dirty, document, {
      reload: () => reloads++,
    });
    show({ file: "file", summary });
    const all = (node) => [node, ...(node.kids || []).flatMap(all)];
    return {
      find: (tag, text) => all(box).find((n) => n.tag === tag && (!text || n.textContent === text)),
      text: () => all(box).map((n) => n.textContent || "").join("\n"),
      reloads: () => reloads,
    };
  };
  const counts = Object.fromEntries(
    ["aliases", "menus", "renames", "controls", "presets", "layouts"].map((k) => [k, { added: 0, conflicts: 0 }]),
  );
  const nothing = { counts, avatars: 1, added: 0, conflicts: 0, automatic: 0, reserved: 0, clashing: 0 };
  let d = open(nothing, null);
  assert.equal(d.find("button", "Import").disabled, true);
  assert.match(d.text(), /nothing new/);
  d.find("button", "Cancel").onclick();
  assert.equal(d.reloads(), 0);

  const clash = { ...nothing, counts: { ...counts, presets: { added: 0, conflicts: 2 } }, conflicts: 2, automatic: 1, reserved: 3, clashing: 4 };
  const modes = [];
  let broken = true;
  d = open(clash, async (file, mode) => {
    modes.push(mode);
    if (broken) throw Error("disk full");
    return { summary: clash, backup: "before-setup-import-x.json", paused: true };
  }, true);
  assert.match(d.text(), /2 different from yours/);
  assert.match(d.text(), /Automatic page/);
  assert.match(d.text(), /unsaved edits will be lost/);
  assert.equal(d.find("button", "Import").disabled, true);
  d.find("select").onchange({ target: { value: "replace" } });
  assert.equal(d.find("button", "Import").disabled, false);
  await d.find("button", "Import").onclick();
  assert.match(d.text(), /disk full.*Nothing was changed/);
  broken = false;
  await d.find("button", "Import").onclick();
  assert.deepEqual(modes, ["replace", "replace"]);
  assert.match(d.text(), /replaced 2/);
  assert.match(d.text(), /Left out 3 because V2OSC's own/);
  assert.match(d.text(), /Left out 4 because they would/);
  assert.match(d.text(), /Listening is paused/);
  assert.match(d.text(), /before-setup-import-x\.json/);
  d.find("button", "Close").onclick();
  assert.equal(d.reloads(), 1);
});

/* ---------- phrases ---------- */
import { said } from "../web/phrases.js";
import { match, normalize } from "../web/commands.js";
import { active, enabledPresets, shown } from "../web/setup.js";
import { actions } from "../web/actions.js";

const data = JSON.parse(readFileSync(new URL("../web/game-data.json", import.meta.url)));
const game = actions(data, { game: data.defaults }, null, null);
// The app's own functions, so these tests follow any change to them.
const bridge = readFileSync(new URL("../web/bridge.js", import.meta.url), "utf8");
const cut = (from, to) => bridge.slice(bridge.indexOf(from), bridge.indexOf(to, bridge.indexOf(from)));
const reserved = Function("game", cut("const reserved =", "const merge =") + "return reserved;")(game);
// What a command does while wearing an avatar: a text, null for nothing, or "ambiguous".
function hearing(db, avatar, avatars) {
  const v = editor(avatar, db);
  let own = 0,
    shared = 0;
  for (const p of v.presets) p.at = p.global ? "shared " + shared++ : "own " + own++;
  v.presets = enabledPresets(v.presets);
  const aliases = (id) => (db.aliases[id] ?? "").split(",").map(normalize).filter(Boolean);
  const run = Function(
    ...["avatars", "aliases", "view", "active", "normalize", "match", "shown", "live", "game", "db"],
    ...["wear", "undo", "apply", "page"],
    cut("function resolve(", "function retryCandidates(") + "return resolve;",
  )(
    ...[avatars, aliases, () => v, active, normalize, match, shown],
    { values: Object.fromEntries(v.controls.map((c) => [c.address, c.type === "Bool" ? false : 0])) },
    { lookup: game.lookup, press: (cmd) => "app " + cmd },
    { game: { groups: Object.fromEntries(data.groups.map(([k]) => [k, true])) } },
    (id) => "wear " + id,
    () => "undo",
    (_, name, steps) => {
      const p = v.presets.find((p) => p.steps === steps);
      if (p) return "preset " + p.at;
      const c = v.controls.find((c) => c.param === steps[0].param);
      return `control|${c.param}|${steps[0].value} ${!!c.inverted} ${c.extra}`;
    },
    () => ({ chat: [] }),
  );
  return (cmd) => {
    try {
      return run(cmd)?.() ?? null;
    } catch (e) {
      if (/Ambiguous/.test(e.message)) return "ambiguous";
      throw e;
    }
  };
}
const safely = (db, f, mode = "keep", avatars = [a, b]) => mergeSetup(db, f, mode, { avatars, reserved });
const setupFile = (parts) => readSetup(JSON.stringify({ format: "v2osc-setup", version: 1, ...parts }));
const on = (param = "Hat", type = "Bool", value = true) => ({ param, type, value });

test("the phrases worked out for a name are those match() takes", () => {
  for (const name of ["hat", "hat two", "set", "size"])
    for (const type of ["Bool", "Int", "Float"]) {
      const all = said(name, type);
      const takes = (cmd) => {
        try {
          match("computer " + cmd, [{ id: "a", controls: [{ name, input: { type, address: "x" } }] }], { avatar: "a", values: { x: 0 } }, () => "");
          return true;
        } catch {
          return false;
        }
      };
      const probes = ["on", "off", "max", "", "half", "to half", "full percent", "a hundred", "to", "twenty to", "fifty percent", "101", "255", "256", "to 135", "set", "up"];
      for (const start of ["", "set "])
        for (const p of probes) {
          const cmd = (start + name + " " + p).trim();
          if (normalize(cmd) === cmd) assert.equal(all.has(cmd), takes(cmd), type + ": " + cmd);
        }
      for (const cmd of [...all].filter((cmd, i) => i % 37 === 0 && normalize(cmd) === cmd)) assert.ok(takes(cmd), type + ": " + cmd);
    }
});
test("an import never takes one of the app's own commands", () => {
  const words = ["panic", "Mute", "stop listening", "undo", "switch back", "stay awake off", "clear chatbox", "jump",
    "zoom fifty", "size 1.78", "size two meters", "say hello", "take a photo"];
  for (const mode of ["keep", "replace"]) {
    for (const w of words) {
      const main = safely(empty(), setupFile({ presets: [{ name: w, steps: [on()] }] }), mode);
      assert.equal(main.db.presets.length, 0, w);
      assert.equal(main.summary.reserved, 1);
      const also = safely(empty(), setupFile({ avatars: { [A]: { presets: [{ name: "Fine", aliases: [w, "good"], steps: [on()] }] } } }), mode);
      assert.deepEqual(also.db.setups[A].presets[0].also, ["good"], w);
      assert.equal(also.summary.reserved, 1);
    }
    // What a control answers to depends on its type.
    const control = (param, type, name, aliases = []) => ({ param, type, name, aliases });
    const f = setupFile({
      controls: [
        control("Glow", "Float", "Zoom"),
        control("Style", "Int", "Style", ["size", "look"]),
        control("Hat", "Bool", "Smooth camera"),
        control("Coat", "Bool", "Zoom", ["smooth", "camera"]),
      ],
    });
    const { db, summary } = safely(empty(), f, mode);
    assert.deepEqual(db.shared.map((c) => [c.param, c.also]), [["Style", ["look"]], ["Coat", ["smooth", "camera"]]]);
    assert.equal(summary.reserved, 3);
    // The type of a renamed control comes from the avatars that have it.
    const names = safely(empty(), setupFile({ renames: { Glow: "Size", Hat: "Panic", Coat: "Size" } }), mode);
    assert.deepEqual(names.db.renames, { Coat: "Size" });
    // An avatar no one has worn yet is checked too.
    const later = setupFile({ avatars: { "avtr_cc": { controls: [control("X", "Bool", "Mute"), { param: "Y", name: "jump" }] } } });
    assert.deepEqual(safely(empty(), later, mode).db.setups.avtr_cc?.controls ?? [], []);
    const hear = hearing(safely(empty(), f, mode).db, a, [a, b]);
    assert.equal(hear("zoom fifty"), "app zoom fifty");
    assert.equal(hear("size two"), "app size two");
  }
  // Your own is yours, also when the file has it too.
  const mine = { ...empty(), presets: [{ name: "Panic", also: ["mute"], global: true, steps: [{ param: "Hat", value: true }] }] };
  const again = safely(mine, file(mine), "replace");
  assert.equal(again.summary.changed + again.summary.reserved, 0);
  assert.deepEqual(again.db, mine);
});
test("your phrases keep their meaning", () => {
  const step = [{ param: "Hat", value: true }];
  const mine = { ...empty(), aliases: { [B]: "fox" }, presets: [{ name: "Winter", also: ["snow"], global: true, steps: step }] };
  const v = editor(a, mine);
  v.controls[1].name = "Jacket";
  saveSetup(mine, a, v.controls, [...v.presets, { name: "Dance", also: ["boogie"], steps: step }]);
  const file1 = setupFile({
    aliases: { [A]: ["fox", "vixen"] },
    presets: [
      { name: "Blizzard", aliases: ["snow", "storm"], steps: [on("Coat")] },
      { name: "Snow", steps: [on("Coat")] },
      { name: "Jacket", steps: [on("Coat")] },
      { name: "wear fox", steps: [on("Coat")] },
    ],
    avatars: {
      [A]: {
        presets: [{ name: "Party", aliases: ["boogie", "snow", "jacket on", "jam"], steps: [on("Coat")] }],
        controls: [{ param: "VF1_Style", type: "Int", name: "Mode", aliases: ["dance", "jacket", "kind"] }],
      },
    },
  });
  for (const mode of ["keep", "replace"]) {
    const { db, summary } = safely(mine, file1, mode);
    assert.deepEqual(db.presets.map((p) => [p.name, p.also]), [["Winter", ["snow"]], ["Blizzard", ["storm"]]], mode);
    const style = db.setups[A].controls.find((c) => c.param.endsWith("Style"));
    assert.deepEqual([style.name, style.also], ["Mode", ["kind"]]);
    const hear = hearing(db, a, [a, b]),
      was = hearing(mine, a, [a, b]);
    for (const cmd of ["snow", "winter", "dance", "boogie", "jacket", "jacket on", "jacket off"])
      assert.equal(hear(cmd), was(cmd), mode + ": " + cmd);
    assert.equal(hear("wear fox"), "wear " + (mode === "keep" ? B : A));
    assert.ok(summary.clashing >= 7);
    assert.equal(safely(db, file1, mode).summary.changed, 0);
  }
});
test("your name for a control everywhere beats the file's name on one avatar", () => {
  const mine = { ...empty(), renames: { Hat: "Cap" } };
  const f = setupFile({ avatars: { [B]: { controls: [{ param: "VF9_Hat", type: "Bool", name: "Topper" }] } } });
  const kept = safely(mine, f);
  assert.equal(kept.summary.counts.controls.conflicts, 1);
  assert.equal(editor(b, kept.db).controls[0].name, "Cap");
  assert.equal(editor(b, safely(mine, f, "replace").db).controls[0].name, "Topper");
  const same = setupFile({ avatars: { [B]: { controls: [{ param: "VF9_Hat", type: "Bool", name: "Cap" }] } } });
  assert.equal(safely(mine, same).summary.conflicts, 0);
});
test("a file cannot change what your own preset does", () => {
  const mine = { ...empty(), presets: [{ name: "Winter", also: [], global: true, steps: [{ param: "Hat", value: true }] }] };
  for (const more of [{ inverted: true }, { links: ["Coat"] }, { removed: true }]) {
    const f = setupFile({ avatars: { [A]: { controls: [{ param: "Hat", type: "Bool", name: "Hat", ...more }] } } });
    const { db, summary } = safely(mine, f);
    assert.deepEqual(editor(a, db), editor(a, mine));
    assert.equal(summary.clashing, 1);
  }
});
test("whatever the file, your phrases survive keep, no import takes a command, and twice is once", () => {
  let seed = Number(process.env.PORTABLE_SEED || 11);
  const r = (n) => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0), Math.floor((seed / 2 ** 32) * n));
  const pick = (list) => list[r(list.length)];
  const many = (n, make) => Array.from({ length: r(n + 1) }, make);
  const avatars = [a, scan(B, "VF3_", ["Hat", "Coat Disabled", "Style:Int", "Mute"])];
  const names = ["hat", "Cap", "snow", "hat two", "Style", "fox", "wear fox", "mute", "Zoom", "size", "panic", "clothes", "Outfit Hat", "winter", "coat on", "undo"];
  const N = () => pick(names);
  const P = () => pick(["", "VF1_"]) + pick(["Hat", "Coat", "Glow", "Style", "Mute", "Coat Disabled"]);
  const T = { Glow: "Float", Style: "Int" };
  const S = () => {
    const param = P(),
      type = T[param.replace("VF1_", "")];
    return { param, name: pick([undefined, N()]), ...(type === "Int" ? { int: true, value: r(9) } : { value: type ? r(9) / 9 : !!r(2) }) };
  };
  const C = () => {
    const param = P();
    const c = { param, type: T[param.replace("VF1_", "")] || "Bool", name: N(), also: many(2, N), extra: r(4) ? [] : [P()], use: r(6) > 0 };
    return { ...c, auto: !r(3), removed: !r(7), inverted: !r(6), menu: pick(["Clothes", "Other"]) };
  };
  const preset = (global) => ({ name: N(), also: many(2, N), global, steps: [S(), ...many(1, S)] });
  const random = () => ({
    ...empty(),
    aliases: Object.fromEntries(many(2, () => [pick([A, B]), many(2, N).join(", ")])),
    menus: r(3) ? {} : { Clothes: N() },
    renames: Object.fromEntries(many(2, () => [pick(["Hat", "Style", "Glow"]), N()])),
    shared: many(1, () => ({ ...C(), shared: true })),
    presets: many(2, () => preset(true)),
    setups: Object.fromEntries(many(2, () => [pick([A, B, "avtr_cc"]), { controls: many(3, C), presets: many(2, () => preset(false)), order: [], slots: [] }])),
  });
  const commands = [...new Set(names.map(normalize))].flatMap((n) => [n, n + " on", n + " off", n + " fifty", n + " two", "set " + n + " to fifty", "wear " + n, "clothes " + n + " on", n + " hat on"]);
  // How many parts of the file answer to a command on this avatar.
  const sharing = (f, id, cmd) => {
    const own = f.avatars[id] || { controls: [], presets: [] };
    const presets = [...f.presets, ...own.presets].map((p) => [p.name, ...p.aliases].map((n) => [n]));
    const menus = ["Clothes", "Other", ...Object.values(f.menus)];
    const named = (name, type) => [name, ...menus.map((m) => m + " " + name)].map((n) => [n, type]);
    const controls = [...f.controls, ...own.controls].map((c) => [...named(c.name, "Any"), ...c.aliases.map((n) => [n, "Any"])]);
    const renames = Object.values(f.renames).map((n) => named(n, "Any"));
    const words = Object.values(f.aliases).flat().map((w) => [["wear " + w]]);
    return [...presets, ...controls, ...renames, ...words].filter((names) => names.some(([n, t]) => said(normalize(n), t).has(cmd))).length;
  };
  const runs = Number(process.env.PORTABLE_FUZZ || 60);
  for (let i = 0; i < runs; i++) {
    const mine = random(),
      f = file(random()),
      was = structuredClone(mine);
    for (const mode of ["keep", "replace"]) {
      const once = safely(mine, f, mode, avatars),
        twice = safely(once.db, f, mode, avatars);
      const about = () => mode + " " + JSON.stringify({ mine, f, once, twice });
      assert.deepEqual(mine, was);
      assert.equal(twice.summary.changed, 0, about());
      assert.deepEqual(twice.db, once.db, about());
      for (const avatar of avatars) {
        const before = hearing(mine, avatar, avatars),
          after = hearing(once.db, avatar, avatars);
        const auto = new Map(editor(avatar, mine).controls.map((c) => [c.param, c.auto && !c.shared && c.use !== false && !c.also.length && !c.extra.length && !c.removed && !c.custom]));
        for (const cmd of commands) {
          const [old, now] = [before(cmd), after(cmd)];
          const why = () => `${avatar.id} "${cmd}": ${old} -> ${now} ${about()}`;
          if (old?.startsWith("app ") || old === "undo") assert.equal(now, old, why());
          // Two parts of one file may still share a phrase, as they did for whoever made it.
          if (mode === "replace" && now === "ambiguous" && old && old !== now)
            assert.ok(sharing(f, avatar.id, cmd) > 1, why());
          if (mode === "replace" || !old || old === "ambiguous") continue;
          // The file may set up a control you never touched, but its phrase goes to nothing else.
          if (old.startsWith("control|") && auto.get(old.split("|")[1])) continue;
          assert.equal(now, old, why());
        }
      }
    }
  }
});
