import { appState } from '#lib/state/app-state.svelte.js';
import type { Backend, GamePage, Snapshot } from '#lib/types/index.js';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, test, vi } from 'vitest';
import Page from './+page.svelte';

const page = (change: Partial<GamePage> = {}) =>
  ({
    presets: ['Sleep', 'Party'],
    here: ['sleep'],
    wearing: true,
    auto: [
      {
        key: 'afk',
        state: 'AFK',
        starts: 'You go AFK',
        ends: 'You come back',
        start: '',
        end: '',
        restore: false,
      },
    ],
    ...change,
  }) as unknown as GamePage;
const rule = (change: Partial<GamePage['auto'][number]>) => [{ ...page().auto[0], ...change }];

const api = {
  gamePage: vi.fn<Backend['gamePage']>(),
  setAuto: vi.fn<Backend['setAuto']>(),
};
const lists = async () => (await screen.findAllByRole('combobox')) as HTMLSelectElement[];
const texts = (list: HTMLSelectElement) => [...list.options].map((option) => option.text);

beforeEach(() => {
  vi.clearAllMocks();
  api.gamePage.mockResolvedValue(page());
  api.setAuto.mockResolvedValue();
  appState.api = api as unknown as Backend;
  appState.snapshot = {
    live: { states: { AFK: true }, height: null, scaling: true },
  } as unknown as Snapshot;
});

test('choosing a preset saves it, and says when the avatar has none like it', async () => {
  render(Page);
  const [start, end] = await lists();
  expect(screen.getByText('VRChat says: AFK.')).toBeVisible();
  expect(texts(start)).toEqual(['Nothing', 'Sleep', 'Party']);
  await userEvent.selectOptions(start, 'Sleep');
  await waitFor(() => expect(api.setAuto).toHaveBeenLastCalledWith('afk', 'Sleep', '', false));
  expect(screen.queryByText(/doesn't have/)).toBeNull();
  await userEvent.selectOptions(end, 'Party');
  expect(screen.getByText("The avatar you're wearing doesn't have: Party")).toBeVisible();
  await userEvent.selectOptions(end, 'Put things back');
  await waitFor(() => expect(api.setAuto).toHaveBeenLastCalledWith('afk', 'Sleep', '', true));
  expect(screen.queryByText(/doesn't have/)).toBeNull();
});

test('a saved choice is shown, also when its preset is deleted', async () => {
  api.gamePage.mockResolvedValue(page({ auto: rule({ start: 'Gone', restore: true }) }));
  render(Page);
  const [start, end] = await lists();
  expect(start.selectedOptions[0].text).toBe('Gone (deleted)');
  expect(end.selectedOptions[0].text).toBe('Put things back');
});

test('two presets with the same name are pointed out, but only on the avatar you wear', async () => {
  const twice = { here: ['Sleep', 'sleep'], auto: rule({ start: 'Sleep' }) };
  api.gamePage.mockResolvedValue(page(twice));
  const { unmount } = render(Page);
  expect(
    await screen.findByText(
      'This avatar has two presets called Sleep, so neither runs. Rename one.'
    )
  ).toBeVisible();
  unmount();
  api.gamePage.mockResolvedValue(page({ ...twice, wearing: false }));
  render(Page);
  await lists();
  expect(screen.queryByText(/two presets/)).toBeNull();
});

test('says when a choice could not be saved, until the next one is', async () => {
  render(Page);
  const [start] = await lists();
  api.setAuto.mockRejectedValueOnce('the disk is full');
  await userEvent.selectOptions(start, 'Sleep');
  expect(await screen.findByText("Couldn't save that. Try again.")).toBeVisible();
  await userEvent.selectOptions(start, 'Nothing');
  expect(screen.queryByText("Couldn't save that. Try again.")).toBeNull();
});

test('without any preset it tells you to make one', async () => {
  api.gamePage.mockResolvedValue(page({ presets: [] }));
  render(Page);
  expect(await screen.findByText('Make a preset on the Presets page first.')).toBeVisible();
});
