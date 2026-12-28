import type { MergeMode, SetupPart, SetupSummary } from '#lib/types/index.js';

const PARTS: { key: SetupPart; name: string }[] = [
  { key: 'aliases', name: 'Avatar voice names' },
  { key: 'controls', name: 'Toggles' },
  { key: 'presets', name: 'Presets' },
  { key: 'menus', name: 'Menu names' },
  { key: 'renames', name: 'Toggle names for all avatars' },
  { key: 'layouts', name: 'Avatar layouts' },
];

/** What the file has for you, one line for each kind of thing that isn't already the same. */
export const partsOf = ({ counts }: SetupSummary) =>
  PARTS.map(({ key, name }) => {
    const { added, conflicts } = counts[key];
    const text = [added && `${added} new`, conflicts && `${conflicts} different from yours`];
    return { key, name, text: text.filter(Boolean).join(', ') };
  }).filter((part) => part.text);

/** What the file wanted and didn't get, in words. */
export const leftOut = ({ reserved, clashing, automatic }: SetupSummary): string[] =>
  [
    reserved && `Left out ${reserved} because V2OSC's own commands use those words.`,
    clashing && `Left out ${clashing} because they would change what your own phrases do.`,
    automatic &&
      `Left out ${automatic} because your Automatic page uses that preset name, so it would run by itself.`,
  ].filter((line) => typeof line === 'string');

export const coverage = ({ avatars, added, conflicts }: SetupSummary) =>
  `This file covers ${avatars} avatar${avatars === 1 ? '' : 's'}.` +
  (added || conflicts ? '' : " There's nothing new in it.");

export const canImport = ({ added, conflicts }: SetupSummary, mode: MergeMode) =>
  added > 0 || (mode === 'replace' && conflicts > 0);

export function outcome({ added, conflicts }: SetupSummary, mode: MergeMode) {
  if (!conflicts) return `Added ${added}.`;
  return mode === 'replace'
    ? `Added ${added}, replaced ${conflicts}.`
    : `Added ${added}, kept ${conflicts} of yours.`;
}

interface Named {
  id: string;
  name: string;
}

/**
 * The avatars you can export by themselves. The one you picked stays in the list after you stop
 * wearing it, so the choice never turns into "Everything" behind your back.
 */
export function exportChoices(...avatars: (Named | null | undefined)[]): Named[] {
  const names = new Map<string, string>();
  for (const avatar of avatars) {
    if (avatar && !names.has(avatar.id)) names.set(avatar.id, avatar.name);
  }
  return [...names].map(([id, name]) => ({ id, name }));
}
