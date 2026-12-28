import type { LibraryAvatar } from '#lib/types/index.js';

type PermissionKey = 'use_vrcx' | 'use_vrcxd';

export interface SortOrder {
  id: string;
  name: string;
  /** None keeps the program's order, which has the avatars you named first. */
  compare?: (a: LibraryAvatar, b: LibraryAvatar) => number;
  /** The permission it gets its data from: without VRCX there are no upload dates. */
  needs?: PermissionKey;
  /** The date shown on the cards instead of when you last wore it. */
  date?: { word: string; key: 'uploaded' | 'updated' };
}

const uploaded = { word: 'Uploaded', key: 'uploaded' } as const;

// Dates are ISO text, so they compare as text; unknown ones go last.
export const SORTS: SortOrder[] = [
  { id: '', name: 'Named first' },
  {
    id: 'new',
    name: 'Newest upload',
    compare: (a, b) => b.uploaded.localeCompare(a.uploaded),
    needs: 'use_vrcx',
    date: uploaded,
  },
  {
    id: 'old',
    name: 'Oldest upload',
    compare: (a, b) => (a.uploaded || '9999').localeCompare(b.uploaded || '9999'),
    needs: 'use_vrcx',
    date: uploaded,
  },
  {
    id: 'updated',
    name: 'Last updated',
    compare: (a, b) => b.updated.localeCompare(a.updated),
    needs: 'use_vrcx',
    date: { word: 'Updated', key: 'updated' },
  },
  {
    id: 'worn',
    name: 'Last worn',
    compare: (a, b) => b.lastWorn.localeCompare(a.lastWorn),
    needs: 'use_vrcxd',
  },
  {
    id: 'author',
    name: 'Author',
    compare: (a, b) => Number(!a.author) - Number(!b.author) || a.author.localeCompare(b.author),
    needs: 'use_vrcxd',
  },
  { id: 'name', name: 'Name', compare: (a, b) => a.name.localeCompare(b.name) },
];

export const allowedSorts = (settings: Partial<Record<PermissionKey, boolean>>) =>
  SORTS.filter((sort) => !sort.needs || settings[sort.needs]);

/** The avatars whose name, voice name or author has the text, in order. */
export function arrange(list: LibraryAvatar[], search: string, order: SortOrder): LibraryAvatar[] {
  const wanted = search.toLowerCase();
  const found = list.filter((a) =>
    `${a.name} ${a.voice} ${a.author}`.toLowerCase().includes(wanted)
  );
  return order.compare ? found.sort(order.compare) : found;
}

const day = (iso: string) =>
  iso
    ? new Date(iso).toLocaleDateString(undefined, {
        day: 'numeric',
        month: 'short',
        year: 'numeric',
      })
    : 'unknown';

/** The date on a card, which follows the order. "" when there is nothing to say. */
export function dated(avatar: LibraryAvatar, { date }: SortOrder): string {
  if (date) return `${date.word} ${day(avatar[date.key])}`;
  return avatar.lastWorn ? `Worn ${day(avatar.lastWorn)}` : '';
}
