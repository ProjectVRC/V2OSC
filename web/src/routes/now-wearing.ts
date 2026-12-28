import type { Snapshot } from '#lib/types/index.js';

export type LiveControl = Snapshot['controls'][number];

/** The first few of a list, so a warning stays one line. */
export const few = (list: string[]) =>
  list.slice(0, 6).join(', ') + (list.length > 6 ? ` and ${list.length - 6} more` : '');

/** The controls with the text in their name or menu. */
export function matching(controls: LiveControl[], search: string): LiveControl[] {
  const wanted = search.trim().toLowerCase();
  if (!wanted) return controls;
  return controls.filter((c) => `${c.name} ${c.menu}`.toLowerCase().includes(wanted));
}

/** Each control with a key of its own. One you added may change the same thing as a menu's. */
export function keyed(controls: LiveControl[]): { key: string; control: LiveControl }[] {
  const seen = new Map<string, number>();
  return controls.map((control) => {
    const count = seen.get(control.param) ?? 0;
    seen.set(control.param, count + 1);
    return { key: `${count}:${control.param}`, control };
  });
}
