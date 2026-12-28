import type { Control } from '#lib/types/index.js';

/** The category of one of the avatar's own menus. The others are "all", "added" and "removed". */
export const menuCategory = (menu: string) => `menu:${menu}`;
/** The menu a category shows, or null for the other three. */
export const menuOf = (category: string) =>
  category.startsWith('menu:') ? category.slice(5) : null;

const fromAvatar = (controls: Control[]) => controls.filter((c) => !c.custom && !c.removed);

/** The rows a category shows. Removed ones are only listed under Removed. */
export function inCategory(controls: Control[], category: string): Control[] {
  if (category === 'removed') return controls.filter((c) => c.removed);
  if (category === 'added') return controls.filter((c) => c.custom && !c.removed);
  const own = fromAvatar(controls);
  return category === 'all' ? own : own.filter((c) => menuCategory(c.menu) === category);
}

export interface Entry {
  category: string;
  text: string;
  count: number;
}

export function categoryEntries(controls: Control[]): { avatar: Entry[]; yours: Entry[] } {
  const entry = (category: string, text: string): Entry => ({
    category,
    text,
    count: inCategory(controls, category).length,
  });
  const menus = Map.groupBy(fromAvatar(controls), (c) => c.menu);
  return {
    avatar: [
      entry('all', 'All toggles'),
      ...[...menus].map(([menu, list]) => ({
        category: menuCategory(menu),
        text: menu,
        count: list.length,
      })),
    ],
    yours: [entry('added', 'Added by you'), entry('removed', 'Removed')],
  };
}

/** What is shown when the chosen menu is gone or the chosen toggle isn't in it. */
export function settle(
  controls: Control[],
  category: string,
  selected: Control | null
): { category: string; selected: Control | null } {
  const menus = fromAvatar(controls).map((c) => menuCategory(c.menu));
  const known = ['all', 'added', 'removed', ...menus].includes(category);
  const shown = known ? category : (menus[0] ?? 'added');
  const list = inCategory(controls, shown);
  return {
    category: shown,
    selected: selected && list.includes(selected) ? selected : (list[0] ?? null),
  };
}

/** Removing moves on to the neighbour, so clearing out junk is quick. */
export function neighbour(list: Control[], control: Control): Control | null {
  const at = list.indexOf(control);
  return list[at + 1] ?? list[at - 1] ?? null;
}
