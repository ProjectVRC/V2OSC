import { normalize } from "./commands.js";
const loose = (menu) => menu === "Other" || menu === "Main";
const filler = /^(toggle|enable|enabled|active|activated|on|switch|button|bool|radial|slider)$/i;
const status = / (Active|Activated|Enable|Enabled|Disable|Disabled)$/;
const groupBy = (items, key) => {
  const groups = new Map();
  for (const item of items) {
    const k = key(item);
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k).push(item);
  }
  return groups;
};
function short(c) {
  const base = c.name.replace(status, "");
  return base === "Is" ? c.name : base;
}
export function defaults(a, menus = {}) {
  const controls = structuredClone(a.controls);
  for (const list of groupBy(controls, (c) =>
    JSON.stringify([c.menu, short(c).toLowerCase()]),
  ).values()) {
    const [c] = list;
    if (list.length === 1 && !c.main && short(c) !== c.name) {
      c.inverted = / Disable[d]?$/.test(c.name);
      c.name = short(c);
    }
  }
  const plain = new Map();
  for (const c of controls) {
    c.menu_was = c.menu;
    c.menu = (Object.hasOwn(menus, c.menu) && menus[c.menu]) || c.menu;
    if (!loose(c.menu) && filler.test(c.name)) c.name = c.menu.split("›").at(-1).trim();
    plain.set(c, c.name);
  }
  for (const depth of [1, 2, 3]) {
    for (const group of groupBy(controls, (c) => normalize(c.name)).values()) {
      if (new Set(group.map((c) => c.menu)).size < 2) continue;
      const items = group.filter((c) => !loose(c.menu));
      const names = items.map((c) => {
        const parts = c.menu
          .split("›")
          .map((s) => s.trim())
          .slice(-depth);
        const name = plain.get(c);
        if ((normalize(name) + " ").startsWith(normalize(parts.at(-1)) + " ")) parts.pop();
        return [...parts, name].join(" ");
      });
      if (depth === 1 || new Set(names.map(normalize)).size === new Set(items.map((c) => c.menu)).size)
        items.forEach((c, i) => (c.name = names[i]));
    }
  }
  const taken = new Set(controls.filter((c) => !loose(c.menu)).map((c) => normalize(c.name)));
  for (const c of controls) if (loose(c.menu) && taken.has(normalize(c.name))) c.name += " 2";
  for (const list of groupBy(controls, (c) => JSON.stringify([c.menu, c.name.toLowerCase()])).values())
    list.forEach((c, i) => {
      if (i) c.name += " " + (i + 1);
      c.auto = true;
    });
  return controls;
}
