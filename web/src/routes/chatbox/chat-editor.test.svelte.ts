import { appState } from '#lib/state/app-state.svelte.js';
import type { Backend, ChatRow, GamePage } from '#lib/types/index.js';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { ChatEditor } from './chat-editor.svelte.js';

type Saved = GamePage['chat'];

let stored: { chat: Saved; sound: boolean };
const accept = (rows: ChatRow[], sound: boolean): Saved => {
  stored = { chat: rows.map((row) => ({ ...row, problem: '' })), sound };
  return stored.chat;
};
const saveChat = vi.fn<Backend['saveChat']>();
const gamePage = vi.fn(async () => structuredClone(stored) as GamePage);
const settle = () => vi.advanceTimersByTimeAsync(0);
const texts = () => saveChat.mock.calls.map(([rows]) => rows.map((row) => row.text));

/** The next save waits until you let it finish or fail. */
function slowSave() {
  const { promise, resolve, reject } = Promise.withResolvers<void>();
  saveChat.mockImplementationOnce(async (rows, sound) => {
    await promise;
    return accept(rows, sound);
  });
  return { finish: resolve, fail: reject };
}

async function opened() {
  const editor = new ChatEditor();
  await editor.open();
  return editor;
}

beforeEach(() => {
  vi.useFakeTimers();
  stored = { chat: [{ say: 'hi', text: 'Hello', problem: '' }], sound: true };
  saveChat.mockReset().mockImplementation(async (rows, sound) => accept(rows, sound));
  appState.api = { saveChat, gamePage } as unknown as Backend;
});
afterEach(async () => {
  await vi.runAllTimersAsync();
  vi.useRealTimers();
});

test('saves 400 ms after you stop typing', async () => {
  const editor = await opened();
  editor.type(editor.rows[0], { text: 'Hello t' });
  await vi.advanceTimersByTimeAsync(399);
  editor.type(editor.rows[0], { text: 'Hello there' });
  await vi.advanceTimersByTimeAsync(399);
  expect(saveChat).not.toHaveBeenCalled();
  expect(editor.status).toBe('');
  await vi.advanceTimersByTimeAsync(1);
  expect(saveChat.mock.calls).toEqual([[[{ say: 'hi', text: 'Hello there' }], true]]);
  expect(editor.status).toBe('Saved ✓');
});

test('saves at once on leaving a field, and only once', async () => {
  const editor = await opened();
  editor.flush();
  await settle();
  expect(saveChat).not.toHaveBeenCalled(); // nothing was typed
  editor.type(editor.rows[0], { text: 'Bye' });
  editor.flush();
  await vi.advanceTimersByTimeAsync(1000);
  expect(texts()).toEqual([['Bye']]);
});

test('saves go one at a time and in order', async () => {
  const editor = await opened();
  const first = slowSave();
  editor.type(editor.rows[0], { text: 'one' });
  editor.flush();
  await settle();
  editor.type(editor.rows[0], { text: 'two' });
  editor.flush();
  await vi.advanceTimersByTimeAsync(1000);
  expect(texts()).toEqual([['one']]);
  first.finish();
  await settle();
  expect(texts()).toEqual([['one'], ['two']]);
  expect(stored.chat[0].text).toBe('two');
});

test('"Saved" shows only when nothing changed since', async () => {
  const editor = await opened();
  const slow = slowSave();
  editor.type(editor.rows[0], { text: 'one' });
  editor.flush();
  await settle();
  editor.type(editor.rows[0], { text: 'two' });
  slow.finish();
  await settle();
  expect(editor.status).toBe('');
  expect(editor.rows[0].text).toBe('two');
  await vi.advanceTimersByTimeAsync(400);
  expect(editor.status).toBe('Saved ✓');
});

test('a draft that failed to save is kept, and tried again when you come back', async () => {
  const editor = await opened();
  saveChat.mockRejectedValueOnce('the disk is full');
  editor.type(editor.rows[0], { text: 'Precious' });
  editor.setSound(false);
  await settle();
  expect(editor.note).toBe("Couldn't save: the disk is full. Your messages are still here.");
  expect(editor.status).toBe('');
  await vi.advanceTimersByTimeAsync(5000);
  expect(saveChat).toHaveBeenCalledTimes(1);

  await editor.open();
  expect(editor.rows[0].text).toBe('Precious');
  expect(editor.sound).toBe(false);
  expect(editor.note).toBe('Not saved yet. Trying again…');
  await vi.advanceTimersByTimeAsync(400);
  expect(stored).toMatchObject({ chat: [{ text: 'Precious' }], sound: false });
  expect(editor.note).toBe('');
  expect(editor.status).toBe('Saved ✓');
});

test('coming back waits for the save that is still under way', async () => {
  const editor = await opened();
  const slow = slowSave();
  editor.type(editor.rows[0], { text: 'Late' });
  const opening = editor.open();
  await settle();
  expect(gamePage).toHaveBeenCalledTimes(1);
  slow.finish();
  await opening;
  expect(editor.rows[0].text).toBe('Late');
});

test('coming back keeps a draft whose save fails meanwhile', async () => {
  const editor = await opened();
  const slow = slowSave();
  editor.type(editor.rows[0], { text: 'Late' });
  const opening = editor.open();
  slow.fail();
  await opening;
  expect(editor.rows[0].text).toBe('Late');
  expect(editor.note).toBe('Not saved yet. Trying again…');
});

test('coming back otherwise shows what the program has', async () => {
  const editor = await opened();
  stored = { chat: [{ say: '', text: 'New', problem: 'Phrase already in use' }], sound: false };
  await editor.open();
  expect(editor.rows).toEqual(stored.chat);
  expect(editor.sound).toBe(false);
  expect(editor.note).toBe('');
});

test('empty rows are not sent, and each problem lands on its own row', async () => {
  const editor = await opened();
  editor.add();
  editor.add();
  await vi.advanceTimersByTimeAsync(1000);
  expect(saveChat).not.toHaveBeenCalled();
  saveChat.mockResolvedValueOnce([
    { say: 'hi', text: 'Hello', problem: '' },
    { say: 'hi', text: 'Again', problem: 'Duplicate phrase' },
  ]);
  editor.type(editor.rows[2], { say: 'hi', text: 'Again' });
  editor.flush();
  await settle();
  expect(texts()).toEqual([['Hello', 'Again']]);
  expect(editor.rows.map((row) => row.problem)).toEqual(['', '', 'Duplicate phrase']);
});

test('deleting a message saves at once, with what you had typed', async () => {
  const editor = await opened();
  editor.add();
  editor.type(editor.rows[1], { text: 'Stays' });
  editor.remove(editor.rows[0]);
  await vi.advanceTimersByTimeAsync(1000);
  expect(texts()).toEqual([['Stays']]);
});
