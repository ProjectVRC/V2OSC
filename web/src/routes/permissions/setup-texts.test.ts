import type { SetupPart, SetupSummary } from '#lib/types/index.js';
import { describe, expect, it } from 'vitest';
import { canImport, coverage, exportChoices, leftOut, outcome, partsOf } from './setup-texts.js';

const none = { added: 0, conflicts: 0 };
const summary = (
  numbers: Partial<SetupSummary> = {},
  counts: Partial<SetupSummary['counts']> = {}
): SetupSummary => ({
  avatars: 1,
  added: 0,
  conflicts: 0,
  changed: 0,
  reserved: 0,
  clashing: 0,
  automatic: 0,
  ...numbers,
  counts: {
    ...(Object.fromEntries(
      ['aliases', 'controls', 'presets', 'menus', 'renames', 'layouts'].map((key) => [key, none])
    ) as Record<SetupPart, typeof none>),
    ...counts,
  },
});

describe('the words of an import', () => {
  it('names only what the file has something for', () => {
    const found = summary(
      {},
      { presets: { added: 2, conflicts: 1 }, menus: { added: 0, conflicts: 3 } }
    );
    expect(partsOf(found)).toEqual([
      { key: 'presets', name: 'Presets', text: '2 new, 1 different from yours' },
      { key: 'menus', name: 'Menu names', text: '3 different from yours' },
    ]);
  });

  it('says what was left out and why', () => {
    expect(leftOut(summary())).toEqual([]);
    expect(leftOut(summary({ reserved: 1, clashing: 2, automatic: 3 }))).toEqual([
      "Left out 1 because V2OSC's own commands use those words.",
      'Left out 2 because they would change what your own phrases do.',
      'Left out 3 because your Automatic page uses that preset name, so it would run by itself.',
    ]);
  });

  it('counts the avatars', () => {
    expect(coverage(summary({ added: 1 }))).toBe('This file covers 1 avatar.');
    expect(coverage(summary({ avatars: 2 }))).toBe(
      "This file covers 2 avatars. There's nothing new in it."
    );
  });

  it('only imports when that would change something', () => {
    expect(canImport(summary({ added: 1 }), 'keep')).toBe(true);
    expect(canImport(summary({ conflicts: 1 }), 'keep')).toBe(false);
    expect(canImport(summary({ conflicts: 1 }), 'replace')).toBe(true);
    expect(canImport(summary(), 'replace')).toBe(false);
  });

  it('says what became of the differences', () => {
    expect(outcome(summary({ added: 2 }), 'replace')).toBe('Added 2.');
    expect(outcome(summary({ added: 2, conflicts: 1 }), 'keep')).toBe('Added 2, kept 1 of yours.');
    expect(outcome(summary({ added: 2, conflicts: 1 }), 'replace')).toBe('Added 2, replaced 1.');
  });
});

describe('exportChoices', () => {
  it('lists each avatar once', () => {
    const fox = { id: 'avtr_abc', name: 'Fox' };
    expect(exportChoices(null, undefined)).toEqual([]);
    expect(exportChoices(fox, { ...fox }, { id: 'avtr_def', name: 'Cat' })).toEqual([
      fox,
      { id: 'avtr_def', name: 'Cat' },
    ]);
  });
});
