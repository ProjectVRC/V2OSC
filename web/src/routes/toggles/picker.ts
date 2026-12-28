import type { Control, EditorData, Parameter } from '#lib/types/index.js';

export const folderOf = (p: Parameter) => p.label.split(' › ').slice(0, -1).join(' › ') || 'Other';
const shortName = (p: Parameter) => p.label.split(' › ').at(-1) ?? p.label;

export const wordsOf = (search: string) => search.toLowerCase().split(/\s+/).filter(Boolean);

/** What the picker can offer for a control, worked out once when it opens. */
export interface Offer {
  /** Several things to change along with it, all of its type so they take the same value. */
  adding: boolean;
  /** Everything on the avatar, to recognise what you flip. */
  params: Parameter[];
  free: Parameter[];
  folders: string[];
  /** The folder to begin in. */
  folder: string;
  /** What it controls now, if that can still be chosen. */
  picked: Parameter[];
  /** Its name in the list, with the folders in front when `full`. */
  nameOf(p: Parameter, full: boolean): string;
  matches(p: Parameter, words: string[]): boolean;
  /** Why something you flipped isn't on offer. */
  why(p: Parameter): string;
}

export function offer(current: EditorData, control: Control, adding: boolean): Offer {
  const { params, controls } = current;
  const taken = new Map(
    adding ? [] : controls.filter((c) => c !== control && c.param).map((c) => [c.param, c])
  );
  const extra = control.extra ?? [];
  const here = (control.more ?? []).filter((m) => extra.includes(m.saved)).map((m) => m.param);
  const own = new Set(adding ? [control.param, ...extra, ...here] : []);
  const free = params.filter(
    (p) => !taken.has(p.param) && (!adding || (p.type === control.type && !own.has(p.param)))
  );
  // Adding to a toggle, you know your other toggles by the names you gave them.
  const named = adding ? controls.filter((c) => c.param && c.name && !c.removed) : [];
  const toggles = new Map(named.map((c) => [c.param, c.name]));
  const folders = [...new Set(free.map(folderOf))].sort(
    (a, b) => Number(a === 'Other') - Number(b === 'Other') || a.localeCompare(b)
  );
  const picked = adding ? [] : free.filter((p) => p.param === control.param);

  // Adding starts beside the toggle itself, or else among your other toggles.
  const main = params.filter((p) => p.param === control.param).slice(0, 1);
  const near = adding ? [...main, ...free.filter((p) => toggles.has(p.param))] : picked;
  const folder = near.map(folderOf).find((f) => folders.includes(f)) ?? folders[0] ?? '';

  return {
    adding,
    params,
    free,
    folders,
    folder,
    picked,
    nameOf: (p, full) => toggles.get(p.param) || (full ? p.label : shortName(p)),
    matches(p, words) {
      const text = `${p.label} ${p.param} ${toggles.get(p.param) ?? ''}`.toLowerCase();
      return words.every((word) => text.includes(word));
    },
    why(p) {
      if (adding) {
        return own.has(p.param)
          ? `“${p.label}” is already on this toggle. Flip a different one.`
          : `“${p.label}” is a ${p.type} and this toggle is a ${control.type}, so they can't share a value. A preset can do both.`;
      }
      const have = taken.get(p.param);
      const where = have?.removed ? ', under Removed.' : '.';
      return `That one is already in your toggles as “${have?.name || p.label}”${where} Flip a different one.`;
    },
  };
}
