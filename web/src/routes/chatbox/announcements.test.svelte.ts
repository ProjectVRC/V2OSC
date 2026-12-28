import { appState } from '#lib/state/app-state.svelte.js';
import type { Backend } from '#lib/types/index.js';
import { expect, test, vi } from 'vitest';
import { Announcements } from './announcements.svelte.js';

const setAnnounce = vi.fn<Backend['setAnnounce']>();
const announce = { on: false, hide: false, nickname: '', icon: '🤖', hidden_line: 'Done.' };

test('a change that fails leaves a newer one alone, which carries both', async () => {
  appState.api = { setAnnounce } as unknown as Backend;
  const told = new Announcements(announce);
  setAnnounce.mockRejectedValueOnce('the disk is full').mockResolvedValueOnce();
  const results = await Promise.all([told.save({ on: true }), told.save({ hide: true })]);
  expect(results).toEqual(["Couldn't save that. Try again.", '']);
  expect(setAnnounce).toHaveBeenLastCalledWith(true, '', true);
  expect([told.on, told.hide]).toEqual([true, true]);

  // The next failure goes back to what was saved, not to where the page started.
  setAnnounce.mockRejectedValueOnce('the disk is full');
  await told.save({ on: false });
  expect([told.on, told.hide]).toEqual([true, true]);
});
