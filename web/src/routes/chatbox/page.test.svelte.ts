import { appState } from '#lib/state/app-state.svelte.js';
import type { Backend, GamePage, Snapshot } from '#lib/types/index.js';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, test, vi } from 'vitest';
import Page from './+page.svelte';

const api = {
  gamePage: vi.fn<Backend['gamePage']>(),
  gamePress: vi.fn(async () => 'Cleared'),
  sendChat: vi.fn(async () => 'Sent to the chatbox'),
  saveChat: vi.fn<Backend['saveChat']>(),
  setAnnounce: vi.fn<Backend['setAnnounce']>(),
};
const note = () => document.querySelector('#gamenote');

beforeEach(() => {
  vi.clearAllMocks();
  api.saveChat.mockImplementation(async (rows) => rows.map((row) => ({ ...row, problem: '' })));
  api.setAnnounce.mockResolvedValue();
  api.gamePage.mockImplementation(
    async () =>
      ({
        groups: [{ key: 'chat', title: 'Chatbox', on: true, commands: [] }],
        chat: [{ say: 'hi', text: 'Hello', problem: 'Phrase already in use' }],
        sound: true,
        announce: {
          on: false,
          hide: false,
          nickname: '',
          icon: '🤖',
          hidden_line: 'Consider it done.',
        },
      }) as unknown as GamePage
  );
  appState.api = api as unknown as Backend;
  appState.snapshot = { settings: { wake: 'computer' } } as unknown as Snapshot;
});

test('typing saves on leaving the field, and says so', async () => {
  render(Page);
  const text = await screen.findByLabelText('What appears in the chatbox');
  expect(screen.getByText('Phrase already in use')).toBeVisible();
  await userEvent.type(text, ' you');
  await fireEvent.change(text);
  expect(await screen.findByText('Saved ✓')).toBeVisible();
  expect(api.saveChat).toHaveBeenLastCalledWith([{ say: 'hi', text: 'Hello you' }], true);
  expect(screen.queryByText('Phrase already in use')).toBeNull();
});

test('leaving the page still saves', async () => {
  const { unmount } = render(Page);
  await userEvent.type(await screen.findByLabelText('What you say'), '!');
  api.saveChat.mockClear();
  unmount();
  await waitFor(() =>
    expect(api.saveChat).toHaveBeenCalledExactlyOnceWith([{ say: 'hi!', text: 'Hello' }], true)
  );
});

test('a tenth line is refused, and the caret stays', async () => {
  render(Page);
  const text = await screen.findByLabelText<HTMLTextAreaElement>('What appears in the chatbox');
  expect(text).toHaveAttribute('maxlength', '144');
  expect(screen.getByLabelText('What you say')).toHaveAttribute('maxlength', '60');
  const nine = 'a\nb\nc\nd\ne\nf\ng\nh\ni';
  await fireEvent.input(text, { target: { value: nine } });
  text.setSelectionRange(1, 1);
  await userEvent.type(text, '{Enter}', { initialSelectionStart: 1, initialSelectionEnd: 1 });
  expect(text).toHaveValue(nine);
  expect(text.selectionStart).toBe(1);
  expect(screen.getByText("VRChat's chatbox holds 9 lines, so that didn't fit.")).toBeVisible();
  await userEvent.type(text, 'x');
  expect(screen.queryByText("VRChat's chatbox holds 9 lines, so that didn't fit.")).toBeNull();
});

test('a new message gets the focus, and deleting one with text asks first', async () => {
  const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
  render(Page);
  await userEvent.click(await screen.findByRole('button', { name: '+ Add message' }));
  const boxes = screen.getAllByLabelText('What appears in the chatbox');
  expect(boxes).toHaveLength(2);
  expect(boxes[1]).toHaveFocus();
  await userEvent.click(screen.getAllByTitle('Delete')[1]);
  expect(confirm).not.toHaveBeenCalled();
  await userEvent.click(screen.getByTitle('Delete'));
  expect(confirm).toHaveBeenCalledWith('Delete the message “Hello”?');
  expect(screen.getAllByLabelText('What you say')).toHaveLength(1);
  confirm.mockReturnValue(true);
  await userEvent.click(screen.getByTitle('Delete'));
  expect(screen.getByText('No messages yet.')).toBeVisible();
  await waitFor(() => expect(api.saveChat).toHaveBeenLastCalledWith([], true));
});

test('Send and Clear show the answer, also when it is a problem', async () => {
  render(Page);
  await userEvent.click(await screen.findByRole('button', { name: 'Send' }));
  expect(api.sendChat).toHaveBeenCalledWith('Hello');
  await waitFor(() => expect(note()).toHaveTextContent('Sent to the chatbox'));
  api.gamePress.mockRejectedValueOnce('VRChat not found');
  await userEvent.click(screen.getByRole('button', { name: 'Clear chatbox' }));
  expect(api.gamePress).toHaveBeenCalledWith('clear chatbox');
  await waitFor(() => expect(note()).toHaveTextContent('VRChat not found'));
});

test('the preview follows the nickname and Hide names', async () => {
  render(Page);
  expect(await screen.findByText('🤖 Computer >> Glasses on')).toBeVisible();
  const nickname = screen.getByLabelText('Nickname');
  await userEvent.type(nickname, 'Bob');
  expect(screen.getByText('🤖 Bob >> Glasses on')).toBeVisible();
  expect(api.setAnnounce).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole('switch', { name: 'Hide names' }));
  expect(screen.getByText('🤖 Bob >> Consider it done.')).toBeVisible();
  await waitFor(() => expect(api.setAnnounce).toHaveBeenLastCalledWith(false, 'Bob', true));
});

test('an announcement switch that fails to save goes back, and the nickname stays', async () => {
  render(Page);
  const announce = await screen.findByRole('switch', { name: 'Announce commands' });
  await userEvent.type(screen.getByLabelText('Nickname'), 'Bob');
  api.setAnnounce.mockRejectedValue('the disk is full');
  await userEvent.click(announce);
  await waitFor(() => expect(note()).toHaveTextContent("Couldn't save that. Try again."));
  expect(announce).not.toBeChecked();
  expect(screen.getByLabelText('Nickname')).toHaveValue('Bob');
});
