// What a name answers to when spoken, as match() in commands.js and resolve() in bridge.js hear it.
import { normalize, words } from "./commands.js";
import { active, editor, enabledPresets, keyOf } from "./setup.js";

const counts = Array.from({ length: 256 }, (_, n) => (n <= 100 ? words(n) : String(n)));
// match() also hears "to" for "two", and these for fifty and one hundred.
const spoken = (list) => [
  ...list.flatMap((w) => (/\btwo$/.test(w) ? [w, w.replace(/two$/, "to")] : [w])),
  ...["half", "full", "hundred", "a hundred"],
];
const amounts = { Int: spoken(counts), Float: spoken(counts.slice(0, 101)).flatMap((w) => [w, w + " percent"]) };
amounts.Any = [...amounts.Int, ...amounts.Float];
const cache = new Map();
// Every command a control with this normalized name takes. Without a type it is a fixed phrase, and
// "Any" is a control whose type is not known.
export function said(name, type) {
  if (!type) return new Set([name]);
  const key = type + ":" + name;
  if (cache.has(key)) return cache.get(key);
  const all = new Set([name + " off"]);
  if (type !== "Int" && type !== "Bool") all.add(name + " max");
  if (type !== "Float") all.add(name).add(name + " on");
  for (const start of [name + " ", name + " to ", `set ${name} `, `set ${name} to `])
    for (const amount of amounts[type] || []) all.add(start + amount);
  if (cache.size > 2000) cache.clear();
  cache.set(key, all);
  return all;
}
const tail = new Set(["on", "off", "max", "to", "percent", ...amounts.Int.flatMap((w) => w.split(" "))]);
// Two names can only share a command when this is equal, which spares comparing all of them.
function stem(name) {
  const parts = name.split(" ");
  while (parts[0] === "set") parts.shift();
  while (parts.length && tail.has(parts.at(-1))) parts.pop();
  while (parts[0] === "set") parts.shift();
  return parts.join(" ");
}
function overlap(a, b) {
  if (a.name === b.name) return true;
  const [few, many] = [said(a.name, a.type), said(b.name, b.type)].sort((x, y) => x.size - y.size);
  for (const phrase of few) if (many.has(phrase)) return true;
  return false;
}
// Those of the new entries that take a command away from an old one, or from the app itself.
export function collisions(fresh, old, reserved) {
  if (!fresh.length) return [];
  const near = new Map();
  for (const entry of old) {
    const key = stem(entry.name);
    if (!near.has(key)) near.set(key, []);
    near.get(key).push(entry);
  }
  return fresh.flatMap((entry) => {
    for (const phrase of said(entry.name, entry.type)) if (reserved(phrase)) return [{ entry, why: "reserved" }];
    const rivals = near.get(stem(entry.name)) || [];
    return rivals.some((o) => o.owner !== entry.owner && overlap(entry, o)) ? [{ entry, why: "clashing" }] : [];
  });
}

const last = (menu) => (menu || "").split("›").at(-1);
// What can be said while wearing an avatar from the scan.
export function wornView(avatar, db) {
  const v = editor(avatar, db);
  let own = 0,
    shared = 0;
  for (const p of v.presets) p.owner = p.global ? "shared:" + shared++ : "own:" + own++;
  return { controls: v.controls, presets: enabledPresets(v.presets) };
}
// The same from the saved rows alone, for avatars the scan has not seen or that changed since. With
// scanned set, the editor names the automatic ones. Without an ID, what every avatar shares.
export function savedView(db, id, scanned) {
  const setup = (id && db.setups?.[id]) || {};
  const shared = new Map((db.shared || []).map((c) => [keyOf(c.param), c]));
  const controls = (id ? setup.controls || [] : [...shared.values()]).map((row) => {
    const key = keyOf(row.param),
      c = shared.get(key) || row,
      menu = c.menu_was || c.menu || "";
    const name = (c.auto && Object.hasOwn(db.renames || {}, key) && db.renames[key]) || c.name || "";
    return {
      ...c,
      key,
      param: row.param,
      name,
      quiet: scanned && !!c.auto,
      menu_was: menu,
      menu: (Object.hasOwn(db.menus || {}, menu) && db.menus[menu]) || menu,
    };
  });
  const number = (list, kind) => (list || []).map((p, i) => ({ ...p, also: p.also || [], owner: kind + i }));
  const presets = [...number(setup.presets, "own:"), ...number(db.presets, "shared:")];
  return { controls, presets: enabledPresets(presets) };
}
export function phrasesOf(view, wear) {
  const out = [];
  const add = (owner, names, more) => {
    for (const name of new Set(names.map(normalize).filter(Boolean))) out.push({ owner, name, ...more });
  };
  for (const c of view.controls.filter(active)) {
    const names = c.quiet ? [] : [c.name, last(c.menu) + " " + c.name];
    add("control:" + c.param, [...names, ...(c.also || [])], { type: c.type || "Any", control: c });
  }
  for (const p of view.presets) add(p.owner, [p.name, ...p.also], { preset: p });
  for (const [id, text] of Object.entries(wear || {}))
    for (const word of String(text).split(",").map(normalize).filter(Boolean))
      add("wear:" + id, ["wear " + word, "switch to " + word], { word });
  return out;
}
