import { appState } from '#lib/state/app-state.svelte.js';
import type { Backend, LogEntry, Snapshot } from '#lib/types/index.js';
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { expect, it, vi } from 'vitest';
import Page from './+page.svelte';

it('lists what was heard and done until you clear it', async () => {
  let log: LogEntry[] = [
    { time: '12:00:01', said: 'computer hat on', result: 'hat on' },
    { time: '12:00:00', said: '', result: 'Undo' },
  ];
  const take = () => ({ log }) as unknown as Snapshot;
  const clearLog = vi.fn(() => {
    log = [];
    return Promise.resolve();
  });
  appState.snapshot = take();
  appState.api = { clearLog, state: () => Promise.resolve(take()) } as unknown as Backend;
  render(Page);
  const rows = () =>
    [...document.querySelectorAll('.set')].map((row) =>
      [...row.children].map((c) => c.textContent?.replace(/\s+/g, ' ').trim())
    );
  expect(rows()).toEqual([
    ['12:00:01 “computer hat on”', 'hat on'],
    ['12:00:00', 'Undo'],
  ]);

  log = [{ time: '12:00:02', said: '', result: 'Newer' }, ...log];
  appState.snapshot = take();
  await tick();
  expect(rows()[0]).toEqual(['12:00:02', 'Newer']);

  await userEvent.click(screen.getByRole('button', { name: 'Clear' }));
  expect(await screen.findByText('Nothing yet.')).toBeInTheDocument();
  expect(clearLog).toHaveBeenCalledOnce();
  expect(screen.getByRole('button', { name: 'Clear' })).toBeDisabled();
});
