// The portable setup file, described in docs/portable-format.md. Nothing here touches the page,
// the disk or the network: the bridge hands in the profile and stores what comes back.
import { normalize } from "./commands.js";
import { collisions, phrasesOf, savedView, wornView } from "./phrases.js";
import { editor, keyOf } from "./setup.js";

export const FORMAT = "v2osc-setup";
export const VERSION = 1;
const LIMITS = { name: 200, param: 500, avatars: 5000, map: 20000, controls: 10000, presets: 2000 };
const LISTS = { aliases: 200, links: 1000, steps: 10000 };
const TYPES = ["Bool", "Int", "Float"];
const UNSAFE = ["__proto__", "constructor", "prototype"];
const rows = (v) => (Array.isArray(v) ? v : []);
const entries = (v) => Object.entries(v && typeof v === "object" ? v : {});
// Names in scripts normalize cannot read still have to be told apart.
const nameKey = (s) => normalize(s) || s.trim().toLowerCase();
// The editor uses the first control for a parameter and never shows another.
const firsts = (controls) => {
  const seen = new Set();
  return controls.filter((c) => !seen.has(c.param) && seen.add(c.param));
};
const wordsOf = (text) =>
  String(text ?? "")
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);

/* ---------- checking a file: every value from outside passes here ---------- */
const fail = (at, why) => {
  throw Error(at + " " + why);
};
function text(v, at, max = LIMITS.name) {
  if (typeof v !== "string") fail(at, "must be text");
  if (v.length > max) fail(at, `is longer than ${max} characters`);
  return v;
}
function filled(v, at, max) {
  if (!text(v, at, max).trim()) fail(at, "is empty");
  return v;
}
function flag(v, at) {
  if (typeof v !== "boolean") fail(at, "must be true or false");
  return v;
}
function list(v, at, max, read) {
  if (v === undefined) return [];
  if (!Array.isArray(v)) fail(at, "must be a list");
  if (v.length > max) fail(at, `has more than ${max} entries`);
  return v.map((item, i) => read(item, `${at}[${i}]`));
}
function record(v, at) {
  if (!v || typeof v !== "object" || Array.isArray(v)) fail(at, "must be an object");
  return v;
}
function map(v, at, max, key, read) {
  if (v === undefined) return {};
  const all = Object.entries(record(v, at));
  if (all.length > max) fail(at, `has more than ${max} entries`);
  return Object.fromEntries(
    all.map(([k, item]) => {
      const here = `${at}.${k.slice(0, 60)}`;
      if (UNSAFE.includes(k)) fail(here, "is not an allowed name");
      key(k, here);
      return [k, read(item, here)];
    }),
  );
}
const avatarId = (id, at) => {
  if (!/^avtr_[0-9a-f-]{1,64}$/i.test(id)) fail(at, "is not an avatar ID");
};
const param = (v, at) => filled(v, at, LIMITS.param);
const type = (v, at) => (TYPES.includes(v) ? v : fail(at, "must be Bool, Int or Float"));
function word(v, at) {
  if (filled(v, at).includes(",")) fail(at, "has a comma");
  return v.trim();
}
const words = (v, at) => list(v, at, LISTS.aliases, filled);
const menuName = (v, at) => {
  // V2OSC never renames this one, so nobody could undo it.
  if (filled(v, at, LIMITS.param).trim() === "Other") fail(at, "cannot use the menu Other");
  return v;
};
function control(v, at) {
  record(v, at);
  const c = {
    param: param(v.param, at + ".param"),
    name: text(v.name, at + ".name"),
    aliases: words(v.aliases, at + ".aliases"),
    links: list(v.links, at + ".links", LISTS.links, param),
  };
  if (v.type !== undefined) c.type = type(v.type, at + ".type");
  if (v.menu !== undefined) c.menu = text(v.menu, at + ".menu", LIMITS.param);
  for (const k of ["autoName", "inverted", "voice", "removed", "custom"])
    if (v[k] !== undefined) c[k] = flag(v[k], `${at}.${k}`);
  return c;
}
function step(v, at) {
  record(v, at);
  const s = { param: param(v.param, at + ".param"), type: type(v.type, at + ".type"), value: v.value };
  const ok = {
    Bool: typeof s.value === "boolean",
    Int: Number.isInteger(s.value) && s.value >= 0 && s.value <= 255,
    Float: typeof s.value === "number" && s.value >= 0 && s.value <= 1,
  };
  if (!ok[s.type])
    fail(
      at + ".value",
      { Bool: "must be true or false", Int: "must be a whole number from 0 to 255", Float: "must be from 0 to 1" }[
        s.type
      ],
    );
  if (v.name !== undefined) s.name = text(v.name, at + ".name");
  return s;
}
function preset(v, at) {
  record(v, at);
  const steps = list(v.steps, at + ".steps", LISTS.steps, step);
  if (!steps.length) fail(at + ".steps", "is empty");
  return { name: filled(v.name, at + ".name"), aliases: words(v.aliases, at + ".aliases"), steps };
}
const slot = (v, at) => (v === "own" || v === "shared" ? v : fail(at, "must be own or shared"));
function setup(v, at) {
  record(v, at);
  return {
    controls: firsts(list(v.controls, at + ".controls", LIMITS.controls, control)),
    presets: list(v.presets, at + ".presets", LIMITS.presets, preset),
    order: list(v.order, at + ".order", LIMITS.controls, param),
    slots: list(v.slots, at + ".slots", LIMITS.presets * 2, slot),
  };
}
// Returns only the fields the format names, so nothing else in a file can reach the profile.
export function readSetup(raw) {
  let v;
  try {
    v = JSON.parse(raw);
  } catch {
    throw Error("This file is not valid JSON.");
  }
  if (v?.format !== FORMAT) throw Error("This is not a V2OSC setup file.");
  if (!Number.isInteger(v.version) || v.version < 1) throw Error("This setup file has no valid version.");
  if (v.version > VERSION) throw Error("This setup file was made by a newer V2OSC. Update V2OSC first.");
  try {
    return {
      format: FORMAT,
      version: VERSION,
      aliases: map(v.aliases, "aliases", LIMITS.avatars, avatarId, (a, at) =>
        list(a, at, LISTS.aliases, word),
      ),
      menus: map(v.menus, "menus", LIMITS.map, menuName, menuName),
      renames: map(v.renames, "renames", LIMITS.map, param, filled),
      controls: firsts(list(v.controls, "controls", LIMITS.controls, control)),
      presets: list(v.presets, "presets", LIMITS.presets, preset),
      avatars: map(v.avatars, "avatars", LIMITS.avatars, avatarId, setup),
    };
  } catch (e) {
    throw Error("This setup file has a problem: " + e.message + ". Nothing was changed.");
  }
}

/* ---------- between the profile and the file ---------- */
function fromControl(c) {
  const out = { param: c.param, name: c.name ?? "", aliases: rows(c.also), links: rows(c.extra) };
  if (c.type) out.type = c.type;
  const menu = c.menu_was || c.menu;
  if (menu) out.menu = menu;
  // Without this the reader decides, as the editor does for such a row.
  const auto = c.auto ?? (c.custom || c.chosen ? false : undefined);
  if (auto != null) out.autoName = auto;
  if (c.inverted != null) out.inverted = c.inverted;
  if (c.use === false) out.voice = false;
  if (c.removed) out.removed = true;
  if (c.custom) out.custom = true;
  return out;
}
function toControl(c, shared) {
  const out = {
    param: c.param,
    name: c.name,
    also: c.aliases,
    extra: c.links,
    use: c.voice !== false,
    removed: !!c.removed,
    custom: !!c.custom,
  };
  if (shared) out.shared = true;
  if (c.type) out.type = c.type;
  if (c.menu) out.menu = out.menu_was = c.menu;
  if (c.autoName !== undefined) out.auto = c.autoName;
  if (c.inverted !== undefined) out.inverted = c.inverted;
  return out;
}
function fromPreset(p) {
  return {
    name: p.name,
    aliases: rows(p.also),
    steps: rows(p.steps).map((s) => {
      const out = {
        param: s.param,
        type: s.int ? "Int" : typeof s.value === "boolean" ? "Bool" : "Float",
        value: s.value,
      };
      if (s.name) out.name = s.name;
      return out;
    }),
  };
}
function toPreset(p, global) {
  const steps = p.steps.map((s) => {
    const out = { param: s.param, value: s.value };
    if (s.name) out.name = s.name;
    if (s.type === "Int") out.int = true;
    return out;
  });
  return { name: p.name, also: p.aliases, steps, elsewhere: [], ...(global && { global }) };
}

// With an avatar from the scan, only what that avatar uses. Entries a reader would refuse are left
// out and counted, so every exported file can be imported again.
export function exportSetup(db, avatar = null) {
  let left = 0;
  const good = (read, v) => {
    try {
      read(v, "");
      return true;
    } catch {
      left++;
      return false;
    }
  };
  const table = (source, read, wanted) =>
    Object.fromEntries(
      entries(source).filter(([k, v]) => v && wanted(k) && good((x) => map(x, "", 1, ...read), { [k]: v })),
    );
  const mine = (id) => !avatar || id === avatar.id;
  let used = { menu: () => true, key: () => true, control: () => true, preset: () => true };
  if (avatar) {
    const view = editor(avatar, db);
    const menus = new Set([...avatar.controls.map((c) => c.menu), ...view.controls.map((c) => c.menu_was)]);
    const types = new Map(avatar.params.map((p) => [p.key, p.type]));
    // The editor keeps the shared presets in their own order.
    const shared = view.presets.filter((p) => p.global);
    used = {
      menu: (k) => menus.has(k),
      key: (k) => types.has(k),
      control: (c) => types.has(keyOf(c.param)) && (!c.type || types.get(keyOf(c.param)) === c.type),
      preset: (_, i) => !!shared[i]?.steps.length,
    };
  }
  const chosen = rows(db.presets).map((p, i) => used.preset(p, i) && good(preset, fromPreset(p)));
  const out = {
    format: FORMAT,
    version: VERSION,
    aliases: {},
    menus: table(db.menus, [menuName, menuName], used.menu),
    renames: table(db.renames, [param, filled], used.key),
    controls: firsts(rows(db.shared))
      .filter(used.control)
      .map(fromControl)
      .filter((c) => good(control, c)),
    presets: rows(db.presets)
      .filter((_, i) => chosen[i])
      .map(fromPreset),
    avatars: {},
  };
  for (const [id, value] of entries(db.aliases)) {
    if (!mine(id)) continue;
    const said = wordsOf(value).filter((w) => good(word, w));
    if (said.length && good(avatarId, id)) out.aliases[id] = said;
  }
  for (const [id, s] of entries(db.setups)) {
    if (!mine(id) || !good(avatarId, id)) continue;
    const own = rows(s.presets).map((p) => good(preset, fromPreset(p)));
    // A slot stands for the next preset of its kind, so it goes when that preset is left out.
    let ownAt = 0,
      sharedAt = 0;
    const slots = rows(s.slots).filter((global) => (global ? chosen[sharedAt++] : own[ownAt++]));
    const row = {
      controls: firsts(rows(s.controls))
        .map(fromControl)
        .filter((c) => good(control, c)),
      presets: rows(s.presets)
        .filter((_, i) => own[i])
        .map(fromPreset),
      order: rows(s.order).filter((p) => good(param, p)),
      slots: slots.map((global) => (global ? "shared" : "own")),
    };
    if (Object.values(row).some((v) => v.length)) out.avatars[id] = row;
  }
  readSetup(JSON.stringify(out));
  return { file: out, left };
}

/* ---------- merging ---------- */
// VRCFury renumbers its tags with each upload, so names are compared without them, unless one side
// has two controls that only the tag tells apart.
function identity(...sides) {
  const twice = new Set();
  for (const side of sides) {
    const seen = new Map();
    for (const { param } of side) {
      const key = keyOf(param);
      if (seen.has(key) && seen.get(key) !== param) twice.add(key);
      seen.set(key, param);
    }
  }
  return (name) => (twice.has(keyOf(name)) ? name : keyOf(name));
}
const controlText = (c, id) =>
  JSON.stringify([
    id(c.param),
    c.type || "",
    c.autoName ? "" : c.name,
    !!c.autoName,
    c.aliases,
    c.links.map(id),
    c.custom ? c.menu || "" : "", // the avatar decides the menu of its own controls
    c.voice !== false,
    c.inverted ?? null,
    !!c.removed,
    !!c.custom,
  ]);
// OSC sends 32-bit numbers, and the profile's reader may change the last digit of a longer one.
const presetText = (p, id) =>
  JSON.stringify([
    nameKey(p.name),
    p.aliases,
    p.steps.map((s) => [id(s.param), s.type, s.type === "Float" ? Math.fround(s.value) : s.value]),
  ]);
// Saving an avatar stores all its controls. One nobody changed is not the user's own work.
const untouched = (c) =>
  c.autoName && c.voice !== false && !c.aliases.length && !c.links.length && !c.removed && !c.custom;

// Compares only with what was there before the import, so a file never conflicts with itself.
function mergeRows(old, incoming, rule, mode, count, origin) {
  const out = [...old],
    before = old.map(rule.from),
    used = new Set();
  const places = new Map();
  before.forEach((row, i) => {
    const key = rule.key(row);
    if (!places.has(key)) places.set(key, []);
    places.get(key).push(i);
  });
  const wanted = new Set(incoming.map(rule.text));
  for (const row of incoming) {
    const at = places.get(rule.key(row)) || [];
    if (at.some((i) => rule.text(before[i]) === rule.text(row) || (rule.blank?.(before[i]) && rule.blank(row))))
      continue;
    if (rule.blocked?.(row)) {
      count.blocked++;
      continue;
    }
    const spare = at.filter((i) => !used.has(i) && !wanted.has(rule.text(before[i])));
    let place = spare.find((i) => rule.blank?.(before[i]));
    if (rule.clash?.(row) || (place === undefined && at.length)) {
      count.conflicts++;
      if (mode !== "replace") continue;
      place ??= spare[0];
    } else count.added++;
    const made = rule.to(row, old[place]);
    origin.set(made, origin.get(row));
    if (place === undefined) out.push(made);
    else {
      used.add(place);
      out[place] = made;
    }
  }
  return out;
}
function mergeMap(old, incoming, mode, count) {
  const out = { ...old };
  for (const [k, v] of Object.entries(incoming)) {
    const now = Object.hasOwn(out, k) && out[k];
    if (now === v) continue;
    count[now ? "conflicts" : "added"]++;
    if (!now || mode === "replace") out[k] = v;
  }
  return out;
}
// Avatars may have several voice names, so new ones are added. A name another avatar already
// answers to is the conflict.
function mergeAliases(old, incoming, mode, count) {
  const out = { ...old };
  const owners = new Map(),
    given = new Map();
  const add = (to, id, word) => {
    const key = nameKey(word);
    if (!to.has(key)) to.set(key, new Set());
    to.get(key).add(id);
  };
  for (const [id, value] of entries(old)) for (const w of wordsOf(value)) add(owners, id, w);
  for (const [id, said] of Object.entries(incoming)) for (const w of said) add(given, id, w);
  for (const [id, said] of Object.entries(incoming))
    for (const w of said) {
      const key = nameKey(w),
        have = owners.get(key);
      if (have?.has(id)) continue;
      count[have ? "conflicts" : "added"]++;
      if (have && mode !== "replace") continue;
      for (const other of have || [])
        if (!given.get(key).has(other))
          out[other] = wordsOf(out[other])
            .filter((o) => nameKey(o) !== key)
            .join(", ");
      out[id] = [...wordsOf(out[id]), w].join(", ");
    }
  return out;
}
// One pass over the rows, without looking at what their phrases do to each other.
function mergeOnce(db, file, mode, origin) {
  const counter = () => ({ added: 0, conflicts: 0, blocked: 0 });
  const counts = Object.fromEntries(
    ["aliases", "menus", "renames", "controls", "presets", "layouts"].map((k) => [k, counter()]),
  );
  // A rule on the Automatic page finds its preset by name. Someone else's must not take that name,
  // or it would run without being asked for.
  const rules = new Set(
    entries(db.game?.auto)
      .flatMap(([, r]) => [r?.start, r?.end])
      .filter(Boolean)
      .map(normalize),
  );
  const oldShared = rows(db.shared),
    oldPresets = rows(db.presets);
  const oldSetups = db.setups || {};
  const phrases = (p) => [p.name, ...p.aliases].map(nameKey);
  const sharedPhrases = new Set(oldPresets.map(fromPreset).flatMap(phrases));
  // A shared control overrides the avatars' own, so theirs count as already there.
  const changedKeys = new Set(
    entries(oldSetups)
      .flatMap(([, s]) => rows(s.controls))
      .map(fromControl)
      .filter((c) => !untouched(c))
      .map((c) => keyOf(c.param)),
  );
  // Your name for this control on every avatar is yours too, also where the avatar was never saved.
  const renamed = (c) => {
    const key = keyOf(c.param);
    const name = Object.hasOwn(db.renames || {}, key) && db.renames[key];
    return !!name && !c.autoName && !c.custom && c.name !== name;
  };
  const controlRule = (id, shared) => ({
    from: fromControl,
    to: (c, old) => ({ ...toControl(c, shared), param: old?.param || c.param }),
    key: (c) => id(c.param),
    text: (c) => controlText(c, id),
    blank: shared ? undefined : untouched,
    clash: (c) => renamed(c) || (shared && changedKeys.has(keyOf(c.param))),
  });
  const presetRule = (id, global) => ({
    from: fromPreset,
    to: (p) => toPreset(p, global),
    key: (p) => nameKey(p.name),
    text: (p) => presetText(p, id),
    blocked: (p) => rules.has(normalize(p.name)),
    // An avatar's own preset hides a shared one with the same phrase.
    clash: global ? undefined : (p) => sharedPhrases.has(nameKey(p.name)),
  });

  const next = {
    ...db,
    aliases: mergeAliases(db.aliases || {}, file.aliases, mode, counts.aliases),
    menus: mergeMap(db.menus, file.menus, mode, counts.menus),
    renames: mergeMap(db.renames, file.renames, mode, counts.renames),
    shared: mergeRows(
      oldShared,
      file.controls,
      controlRule(identity(oldShared, file.controls), true),
      mode,
      counts.controls,
      origin,
    ),
    presets: mergeRows(oldPresets, file.presets, presetRule(keyOf, true), mode, counts.presets, origin),
    setups: { ...oldSetups },
  };
  for (const [avatar, incoming] of Object.entries(file.avatars)) {
    if (!Object.values(incoming).some((v) => v.length)) continue;
    const old = Object.hasOwn(oldSetups, avatar) ? oldSetups[avatar] : {};
    const id = identity(rows(old.controls), incoming.controls);
    const merged = {
      ...old,
      controls: mergeRows(rows(old.controls), incoming.controls, controlRule(id, false), mode, counts.controls, origin),
      presets: mergeRows(rows(old.presets), incoming.presets, presetRule(id, false), mode, counts.presets, origin),
      order: rows(old.order),
      slots: rows(old.slots),
    };
    // The order of controls and presets is one choice, the avatar's layout.
    const keys = incoming.order.map(keyOf);
    const slots = incoming.slots.map((s) => s === "shared");
    const theirs = {
      order: [...incoming.order, ...merged.order.filter((p) => !keys.includes(keyOf(p)))],
      slots: slots.length ? slots : merged.slots,
    };
    const layout = (v) => JSON.stringify([v.order.map(keyOf), v.slots]);
    if (layout(theirs) !== layout(merged)) {
      const fresh = !merged.order.length && !merged.slots.length;
      counts.layouts[fresh ? "added" : "conflicts"]++;
      if (fresh || mode === "replace") Object.assign(merged, theirs);
    }
    next.setups[avatar] = merged;
  }
  const total = (k) => Object.values(counts).reduce((n, c) => n + c[k], 0);
  const summary = {
    avatars: new Set([...Object.keys(file.aliases), ...Object.keys(file.avatars)]).size,
    counts: Object.fromEntries(
      Object.entries(counts).map(([k, c]) => [k, { added: c.added, conflicts: c.conflicts }]),
    ),
    added: total("added"),
    conflicts: total("conflicts"),
    automatic: total("blocked"),
  };
  summary.changed = summary.added + (mode === "replace" ? summary.conflicts : 0);
  return { db: next, summary };
}

// The file without what was turned down. Each part has a path, and origin remembers it for the rows.
function without(file, dropped, origin) {
  const rowsAt = (list, path) =>
    list.flatMap((row, i) => {
      const at = `${path}/${i}`;
      if (dropped.has(at)) return [];
      const copy = { ...row, aliases: row.aliases.filter((_, j) => !dropped.has(`${at}/${j}`)) };
      origin.set(copy, { at, row });
      return [copy];
    });
  const table = (path) =>
    Object.fromEntries(Object.entries(file[path]).filter(([k]) => !dropped.has(`${path}/${k}`)));
  return {
    ...file,
    aliases: Object.fromEntries(
      Object.entries(file.aliases).map(([id, said]) => [
        id,
        said.filter((w) => !dropped.has(`aliases/${id}/${normalize(w)}`)),
      ]),
    ),
    menus: table("menus"),
    renames: table("renames"),
    controls: rowsAt(file.controls, "controls"),
    presets: rowsAt(file.presets, "presets"),
    avatars: Object.fromEntries(
      Object.entries(file.avatars)
        .filter(([id]) => !dropped.has("avatars/" + id))
        .map(([id, s]) => [
          id,
          {
            ...s,
            controls: rowsAt(s.controls, `avatars/${id}/controls`),
            presets: rowsAt(s.presets, `avatars/${id}/presets`),
          },
        ]),
    ),
  };
}

// What a phrase does depends on everything else an avatar has, so this merges, looks at what can be
// said on each avatar before and after, turns down the parts that do harm, and starts over.
function mergeSafely(db, file, mode, avatars, reserved) {
  const dropped = new Map();
  const scanned = new Map(avatars.map((a) => [a.id, a]));
  const keep = mode !== "replace";
  const before = new Map();
  for (;;) {
    const origin = new Map();
    const result = mergeOnce(db, without(file, dropped, origin), mode, origin);
    const next = result.db;
    const size = dropped.size;
    const drop = (path, why) => {
      const fresh = !dropped.has(path);
      if (fresh) dropped.set(path, why);
      return fresh;
    };
    // Turns down the phrase in this row, or the row when that is its name.
    const dropFrom = (row, name, why) => {
      const from = origin.get(row);
      if (!from) return false;
      const main = normalize(from.row.name) === name;
      const also = from.row.aliases.flatMap((w, j) => (normalize(w) === name ? [`${from.at}/${j}`] : []));
      return main || !also.length ? drop(from.at, why) : also.map((path) => drop(path, why)).some(Boolean);
    };
    const changedMap = (part, key) =>
      Object.hasOwn(file[part], key) && (next[part]?.[key] || "") !== (db[part]?.[key] || "");
    const dropMenus = (c, why) =>
      changedMap("menus", c.menu_was)
        ? drop("menus/" + c.menu_was, why)
        : Object.keys(file.menus)
            .filter((k) => changedMap("menus", k))
            .map((k) => drop("menus/" + k, why))
            .some(Boolean);
    const rowsFor = (id, c) => {
      const near = [...next.shared, ...rows(id && next.setups[id]?.controls)].filter(
        (r) => origin.has(r) && keyOf(r.param) === c.key,
      );
      const exact = near.filter((r) => r.param === c.param);
      return exact.length ? exact : near;
    };
    const dropControl = (id, c, name, why) => {
      const mine = rowsFor(id, c);
      const exact = mine.filter((r) => [r.auto ? "" : r.name, ...r.also].some((n) => normalize(n) === name));
      if (exact.length) return exact.map((r) => dropFrom(r, name, why)).some(Boolean);
      if (changedMap("renames", c.key)) return drop("renames/" + c.key, why);
      const named = mine.filter((r) => !r.auto || !c.auto || r.custom);
      if (named.length) return named.map((r) => drop(origin.get(r).at, why)).some(Boolean);
      return dropMenus(c, why) || mine.map((r) => drop(origin.get(r).at, why)).some(Boolean);
    };
    // Only for effects too indirect to trace. Yours matters more than the rest of the file.
    const giveUp = (id) => {
      if (id && Object.hasOwn(file.avatars, id) && drop("avatars/" + id, "clashing")) return;
      for (const part of ["controls", "presets"]) file[part].forEach((_, i) => drop(`${part}/${i}`, "clashing"));
      for (const part of ["menus", "renames"])
        for (const k of Object.keys(file[part])) drop(`${part}/${k}`, "clashing");
    };

    const same = (a, b) => a === b || JSON.stringify(a) === JSON.stringify(b);
    const everywhere = ["menus", "renames", "shared", "presets"].some((k) => !same(db[k], next[k]));
    const wearing = !same(db.aliases, next.aliases);
    const compare = (id, kind, make) => {
      const key = kind + id;
      const affected = everywhere || (id && !same(db.setups?.[id], next.setups[id]));
      if (!affected && !wearing) return;
      if (!before.has(key)) {
        const view = make(db);
        before.set(key, { view, list: phrasesOf(view, db.aliases) });
      }
      const old = before.get(key);
      const view = affected ? make(next) : old.view,
        list = phrasesOf(view, next.aliases);
      // Another avatar taking over a voice name is still the same command.
      const text = (e) => (e.word ? "" : e.owner) + "\n" + e.name;
      const had = new Set(old.list.map(text)),
        has = new Set(list.map(text));
      const presetRow = (owner) => {
        const [where, i] = owner.split(":");
        return (where === "own" ? next.setups[id].presets : next.presets)[i];
      };
      const fresh = list.filter((e) => !had.has(text(e)));
      const isFresh = new Set(fresh);
      for (const { entry, why } of collisions(
        fresh,
        list.filter((e) => !isFresh.has(e)),
        reserved,
      )) {
        let done;
        if (entry.word) done = drop(`aliases/${entry.owner.slice(5)}/${entry.word}`, why);
        else if (entry.preset && origin.has(presetRow(entry.owner)))
          done = dropFrom(presetRow(entry.owner), entry.name, why);
        else if (entry.preset) {
          // Yours works again, because of a control in the file or because the file's preset took the
          // place of the one that hid it.
          for (const s of entry.preset.steps) {
            const c = view.controls.find((c) => c.param === s.param);
            if (c) done = dropControl(id, c, "", why) || done;
          }
          if (!done)
            for (const row of rows(id && next.setups[id]?.presets))
              if (origin.has(row)) done = drop(origin.get(row).at, why) || done;
        }
        else done = dropControl(id, entry.control, entry.name, why);
        if (!done && dropped.size === size) giveUp(id);
      }
      if (!affected) return;

      // An avatar's own preset hides a shared one with a common phrase. Only one with the same name
      // may do that to yours, and only in replace mode.
      const phrases = (p) => [p.name, ...p.also].map(normalize).filter(Boolean);
      const own = rows(id && next.setups[id]?.presets);
      const hidden = new Set();
      const shown = new Set(view.presets.map((p) => p.owner));
      for (const p of old.view.presets) {
        if (!p.owner.startsWith("shared:") || shown.has(p.owner) || origin.has(presetRow(p.owner))) continue;
        const mine = phrases(p);
        for (const row of own)
          for (const n of phrases(row).filter((n) => mine.includes(n))) {
            hidden.add(p.owner);
            if (keep || normalize(row.name) !== normalize(p.name)) dropFrom(row, n, "clashing");
          }
      }
      if (!keep) return;
      // Your presets still do what they did.
      const does = (v, param) => {
        const c = v.controls.find((c) => c.param === param && !c.removed);
        return c && JSON.stringify([!!c.inverted, c.extra]);
      };
      const now = new Map(view.presets.map((p) => [p.owner, new Set(p.steps.map((s) => s.param))]));
      for (const p of kind === "worn" ? old.view.presets : [])
        for (const { param } of p.steps) {
          const there = hidden.has(p.owner) || now.get(p.owner)?.has(param);
          if (there && does(view, param) === does(old.view, param)) continue;
          const c = old.view.controls.find((c) => c.param === param);
          if (!dropControl(id, c, "", "clashing") && dropped.size === size) giveUp(id);
        }
      // And what you changed yourself still answers to every phrase it had.
      for (const e of old.list) {
        const yours = !e.control || e.control.shared || !untouched(fromControl(e.control));
        if (has.has(text(e)) || !yours || hidden.has(e.owner)) continue;
        const done = e.control && dropControl(id, e.control, e.name, "clashing");
        if (!done && dropped.size === size) giveUp(id);
      }
    };
    compare("", "saved", (d) => savedView(d));
    for (const id of new Set([...Object.keys(db.setups || {}), ...Object.keys(next.setups)]))
      compare(id, "saved", (d) => savedView(d, id, scanned.has(id)));
    for (const [id, a] of scanned) compare(id, "worn", (d) => wornView(a, d));
    if (dropped.size === size) {
      const count = (why) => [...dropped.values()].filter((w) => w === why).length;
      Object.assign(result.summary, { reserved: count("reserved"), clashing: count("clashing") });
      return result;
    }
  }
}
// Rows whose tags differ mean the same control unless the avatar has several by that name. The editor
// uses the first of them.
function withoutTwins(file, avatars) {
  const out = { ...file, avatars: { ...file.avatars } };
  for (const { id, params } of avatars) {
    if (!Object.hasOwn(file.avatars, id)) continue;
    const times = new Map(),
      seen = new Set();
    for (const p of params) times.set(p.key, (times.get(p.key) || 0) + 1);
    const controls = file.avatars[id].controls.filter((c) => {
      const key = keyOf(c.param);
      return times.get(key) > 1 || (!seen.has(key) && seen.add(key));
    });
    out.avatars[id] = { ...file.avatars[id], controls };
  }
  return out;
}
// file comes from readSetup. mode is "keep" (yours wins) or "replace" (the file wins). avatars is the
// scan, and reserved tells whether a command belongs to the app itself.
export function mergeSetup(db, file, mode, { avatars = [], reserved = () => false } = {}) {
  file = withoutTwins(file, avatars);
  const first = mergeSafely(db, file, mode, avatars, reserved);
  const { summary } = first;
  // What stood in the way of one part can itself be gone afterwards. Settling that here means a
  // second import finds nothing to do.
  for (let last = first, i = 0; last.summary.changed && i < 10; i++) {
    last = mergeSafely(last.db, file, mode, avatars, reserved);
    first.db = last.db;
    if (!last.summary.changed) break;
    summary.added += last.summary.added;
    summary.changed += last.summary.changed;
    for (const [k, c] of Object.entries(last.summary.counts)) {
      summary.counts[k].added += c.added;
      if (mode === "replace") summary.counts[k].conflicts += c.conflicts;
    }
    if (mode === "replace") summary.conflicts += last.summary.conflicts;
  }
  return first;
}
