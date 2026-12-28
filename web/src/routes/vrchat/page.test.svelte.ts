import { appState } from '#lib/state/app-state.svelte.js';
import type { Backend, GamePage, Snapshot } from '#lib/types/index.js';
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, test, vi } from 'vitest';
import Page from './+page.svelte';

const snapshot = (live: Partial<Snapshot['live']> = {}) =>
  ({
    settings: { wake: 'computer' },
    live: { states: {}, height: null, scaling: true, ...live },
  }) as unknown as Snapshot;

const api = {
  gamePage: vi.fn<Backend['gamePage']>(),
  gamePress: vi.fn(async () => 'Sent'),
  setZoom: vi.fn(async () => 'Zoom 50'),
  saveHeight: vi.fn(async () => 'Default saved'),
  setGroup: vi.fn(async () => {}),
  state: vi.fn(async () => snapshot()),
};

beforeEach(() => {
  vi.clearAllMocks();
  api.gamePage.mockResolvedValue({
    height: 1.65,
    groups: [
      { key: 'camera', title: 'Camera', on: true, commands: [{ say: 'zoom in', taken: true }] },
      { key: 'chat', title: 'Chatbox', on: true, commands: [] },
      {
        key: 'size',
        title: 'Avatar size',
        on: true,
        commands: [{ say: 'reset size', taken: false }],
      },
      {
        key: 'mute',
        title: 'Mute and unmute',
        on: true,
        commands: [{ say: 'mute', taken: false }],
      },
    ],
  } as unknown as GamePage);
  appState.api = api as unknown as Backend;
  appState.snapshot = snapshot();
});

test('shows every group but the chatbox, and strikes out commands that are taken', async () => {
  render(Page);
  expect(await screen.findByText('Camera')).toBeVisible();
  expect(screen.queryByText('Chatbox')).toBeNull();
  expect(screen.getByRole('button', { name: 'zoom in' })).toHaveClass('taken');
  expect(screen.getByRole('button', { name: 'mute' })).not.toHaveClass('taken');
});

test('follows what VRChat reports without touching what you type', async () => {
  render(Page);
  const height = await screen.findByTitle('Default height in meters');
  expect(height).toHaveValue(1.65);
  await userEvent.clear(height);
  await userEvent.type(height, '1.8');
  appState.snapshot = snapshot({ height: 1.234, states: { MuteSelf: true } });
  expect(await screen.findByText("You're at 1.23 m.")).toBeVisible();
  expect(screen.getByText('VRChat says: muted.')).toBeVisible();
  expect(height).toHaveValue(1.8);
});

test('pressing a command shows the answer', async () => {
  const { container } = render(Page);
  await userEvent.click(await screen.findByRole('button', { name: 'mute' }));
  expect(api.gamePress).toHaveBeenCalledWith('mute');
  await waitFor(() => expect(container.querySelector('#gamenote')).toHaveTextContent('Sent'));
  expect(api.state).toHaveBeenCalled();
});

test('an empty zoom does nothing, Enter sends one', async () => {
  render(Page);
  const zoom = await screen.findByRole('spinbutton', { name: 'Set zoom' });
  await userEvent.click(screen.getByRole('button', { name: 'Set zoom' }));
  expect(api.setZoom).not.toHaveBeenCalled();
  await userEvent.type(zoom, '50{Enter}');
  expect(api.setZoom).toHaveBeenCalledExactlyOnceWith(50);
});

test('an empty default height forgets it, but not one that is no number', async () => {
  render(Page);
  const height = await screen.findByTitle<HTMLInputElement>('Default height in meters');
  const save = screen.getByRole('button', { name: 'Save default' });
  await userEvent.clear(height);
  const validity = vi
    .spyOn(height, 'validity', 'get')
    .mockReturnValue({ badInput: true } as ValidityState);
  await userEvent.click(save);
  expect(api.saveHeight).not.toHaveBeenCalled();
  validity.mockRestore();
  await userEvent.click(save);
  await waitFor(() => expect(api.saveHeight).toHaveBeenCalledExactlyOnceWith(null));
});

test('a voice switch that fails to save goes back and says so', async () => {
  const alert = vi.spyOn(window, 'alert').mockImplementation(() => {});
  render(Page);
  const voice = await screen.findByRole('switch', { name: 'Voice commands for Camera' });
  await userEvent.click(voice);
  await waitFor(() => expect(api.setGroup).toHaveBeenCalledWith('camera', false));
  expect(voice).not.toBeChecked();
  expect(alert).not.toHaveBeenCalled();

  const card = voice.closest<HTMLElement>('.columns');
  const mute = within(card!).getByRole('switch', { name: 'Voice commands for Mute and unmute' });
  api.setGroup.mockRejectedValueOnce('the disk is full');
  await userEvent.click(mute);
  await waitFor(() =>
    expect(alert).toHaveBeenCalledWith("Couldn't save that, so nothing has changed.")
  );
  await waitFor(() => expect(mute).toBeChecked());
});
