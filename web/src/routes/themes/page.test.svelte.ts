import { appState } from '#lib/state/app-state.svelte.js';
import type { Backend, Snapshot } from '#lib/types/index.js';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { expect, it, vi } from 'vitest';
import Page from './+page.svelte';

it('marks the theme and size in use, and changes them with a click', async () => {
  let settings: Record<string, unknown> = { theme: 'midnight' };
  const take = () => ({ settings }) as unknown as Snapshot;
  const setSetting = vi.fn((key: string, value: unknown) => {
    settings = { ...settings, [key]: value };
    return Promise.resolve(true);
  });
  appState.snapshot = take();
  appState.api = { setSetting, state: () => Promise.resolve(take()) } as unknown as Backend;
  render(Page);

  const slate = screen.getByRole('button', { name: /Slate/ });
  expect(screen.getByRole('button', { name: /Midnight/ })).toHaveClass('theme', 'cur');
  expect(slate).toHaveAttribute('data-theme', 'slate');
  expect(slate).not.toHaveClass('cur');
  await userEvent.click(slate);
  await waitFor(() => expect(slate).toHaveClass('cur'));
  expect(document.querySelectorAll('.theme.cur')).toHaveLength(1);

  expect(screen.getByRole('button', { name: 'Default' })).toHaveClass('pick', 'on');
  await userEvent.click(screen.getByRole('button', { name: 'Large' }));
  expect(setSetting).toHaveBeenLastCalledWith('size', 'large');
  await waitFor(() =>
    expect(screen.getByRole('button', { name: 'Large' })).toHaveClass('pick', 'on')
  );
  expect(screen.getByRole('button', { name: 'Default' })).not.toHaveClass('pick');
});
