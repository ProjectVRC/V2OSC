import { defaults } from "./names.js";
import { normalize } from "./commands.js";
export const keyOf = (p) => p.replace(/^(?:VF\d*_|VF_[a-z0-9]{8}_)+/i, "");
export const active = (c) => !c.removed && c.use !== false;
export const shown = (c, v) => (v == null ? null : c.inverted ? !v : v);
export function editor(a, db) {
  if (!a) return null;
  const local = db.setups[a.id] || { controls: [], presets: [] };
  const byName = new Map(a.params.map((p) => [p.param, p]));
  const byKey = new Map();
  for (const p of a.params) byKey.set(p.key, byKey.has(p.key) ? null : p);
  const resolve = (name) => byName.get(name) || byKey.get(keyOf(name));
  const generated = defaults(a, db.menus);
  const bases = new Map(generated.map((c) => [c.param, c]));
  const shared = new Map();
  for (const row of db.shared) {
    const target = resolve(row.param);
    if (target && target.type === row.type) shared.set(target.param, row);
  }
  const controls = [],
    used = new Set();
  for (const entry of [...local.controls, ...db.shared, ...generated]) {
    const c = shared.get(resolve(entry.param)?.param) || entry;
    const p = resolve(c.param);
    if (!p || used.has(p.param) || (c.type && p.type !== c.type)) continue;
    used.add(p.param);
    const base = bases.get(p.param);
    const menu = (!c.custom && base?.menu_was) || c.menu_was || c.menu || "Other";
    const carried = byKey.get(p.key) && Object.hasOwn(db.renames || {}, p.key) && db.renames[p.key];
    const automatic = c.auto ?? (!c.custom && !c.chosen && base?.name === c.name);
    const name = automatic && base ? carried || base.name : c.name;

    const extra = c.extra || [];
    controls.push({
      ...base,
      ...c,
      ...p,
      name,
      auto: !!automatic,
      menu_was: menu,
      menu: (Object.hasOwn(db.menus, menu) && db.menus[menu]) || menu,
      extra,
      also: c.also || [],
      more: extra.map((saved) => ({ saved, param: resolve(saved)?.param || saved })),
    });
  }
  if (local.order) {
    const positions = new Map(local.order.map((name, i) => [keyOf(name), i]));
    controls.sort((a, b) => (positions.get(a.key) ?? Infinity) - (positions.get(b.key) ?? Infinity));
  }
  const own = [...local.presets],
    sharedPresets = [...db.presets];
  const ordered = (local.slots || [])
    .map((global) => (global ? sharedPresets : own).shift())
    .filter(Boolean);
  const presets = [...ordered, ...own, ...sharedPresets].map((p) => {
    const steps = [],
      elsewhere = [];
    for (const step of p.steps) {
      const type = step.int ? "Int" : typeof step.value === "boolean" ? "Bool" : "Float";
      let target = resolve(step.param);
      if (!target && p.global && step.name && !byKey.has(keyOf(step.param))) {
        const side = (p) =>
          p
            .replace(/([a-z])([A-Z])/g, "$1 $2")
            .toLowerCase()
            .match(/(?:^|[^a-z])(left|right)(?:$|[^a-z])/)?.[1];
        const same = controls.filter(
          (c) =>
            !c.removed &&
            c.type === type &&
            normalize(c.name) === normalize(step.name) &&
            !/^(toggle|enable|enabled|on|active|button|switch|slider|radial|bool)$/i.test(step.name) &&
            (!side(c.param) || !side(step.param) || side(c.param) === side(step.param)),
        );
        if (same.length === 1) target = same[0];
      }
      if (target?.type !== type) target = null;
      if (target && used.has(target.param) && !controls.find((c) => c.param === target.param)?.removed)
        steps.push({ ...step, param: target.param, source: step.param });
      else elsewhere.push(step);
    }
    return { ...p, steps, elsewhere, also: p.also || [] };
  });
  return structuredClone({ id: a.id, name: a.name, params: a.params, controls, presets });
}
export function saveSetup(db, a, controls, presets, acts = {}) {
  const previous = editor(a, db);
  db.renames ??= {};
  const original = new Map(defaults(a, db.menus).map((c) => [c.param, c.name]));
  for (const c of controls) {
    const old = previous.controls.find((row) => row.param === c.param);
    if (c.custom || !old || old.name === c.name) continue;
    c.auto = c.name === original.get(c.param);
    const base = keyOf(c.param);
    if (a.params.filter((p) => p.key === base).length !== 1) continue;
    if (c.auto) delete db.renames[base];
    else db.renames[base] = c.name;
  }
  const replaced = new Set(
    [...previous.controls.filter((c) => c.shared), ...controls.filter((c) => c.shared)].map((c) =>
      keyOf(c.param),
    ),
  );
  for (const p of acts.deleted || []) replaced.add(keyOf(p));
  const clean = controls
    .filter((c) => c.param)
    .map((c) => ({ ...c, also: (c.also || []).map((s) => s.trim()).filter(Boolean) }));
  db.shared = db.shared
    .filter((c) => !replaced.has(keyOf(c.param)))
    .concat(clean.filter((c) => c.shared));
  const all = presets.map((p) => ({
    ...p,
    name: p.name.trim(),
    also: p.also.map((s) => s.trim()).filter(Boolean),
    steps: [
      ...p.steps.map((step) => {
        const name = clean.find((c) => c.param === step.param)?.name;
        return { ...step, param: (p.global && step.source) || step.param, name: step.name || name };
      }),
      ...(p.elsewhere || []),
    ],
    elsewhere: [],
  }));
  db.presets = all.filter((p) => p.global);
  const missing = (db.setups[a.id]?.controls || []).filter(
    (c) => !previous.controls.some((v) => keyOf(v.param) === keyOf(c.param)),
  );
  db.setups[a.id] = {
    controls: clean.filter((c) => !c.shared).concat(missing),
    presets: all.filter((p) => !p.global),
    order: clean.map((c) => c.param),
    slots: all.map((p) => !!p.global),
  };
}
export function changes(view, steps, extras = {}) {
  const params = new Map(view.params.map((p) => [p.param, p]));
  const updates = new Map();
  const explicit = new Set(steps.map((s) => s.param));
  for (const step of steps) {
    const c = view.controls.find((c) => c.param === step.param && !c.removed);
    if (!c) throw Error("Save the control first.");
    const raw = shown(c, step.value);
    for (const name of [c.param, ...(extras[c.param] || c.extra || [])]) {
      const p = params.get(name) || params.get(c.more?.find((x) => x.saved === name)?.param);
      if (!p || p.type !== c.type) continue;
      if (p.param !== c.param && explicit.has(p.param)) continue;
      const other = view.controls.find((row) => row.param === p.param);
      const target = other ? shown(other, step.value) : raw;
      const value = p.type === "Bool" ? !!target : Number(target);
      if (
        (p.type === "Float" && !(value >= 0 && value <= 1)) ||
        (p.type === "Int" && (!Number.isInteger(value) || value < 0 || value > 255))
      )
        throw Error("Value out of range");
      if (updates.has(p.address) && updates.get(p.address).value !== value)
        throw Error("Conflicting changes to " + p.label);
      updates.set(p.address, { ...p, value });
    }
  }
  return [...updates.values()].sort((a, b) => Number(!!a.value) - Number(!!b.value));
}
export function clashes(view) {
  const seen = new Set(),
    dup = new Set();
  for (const c of [...view.controls.filter(active), ...view.presets]) {
    for (const name of new Set([c.name, ...c.also].map(normalize).filter(Boolean))) {
      if (seen.has(name)) dup.add(name);
      seen.add(name);
    }
  }
  return [...dup];
}

export function enabledPresets(presets) {
  const own = new Set(
    presets.filter((p) => !p.global).flatMap((p) => [p.name, ...p.also].map(normalize)),
  );
  return presets.filter(
    (p) => p.steps.length && (!p.global || ![p.name, ...p.also].map(normalize).some((n) => own.has(n))),
  );
}
