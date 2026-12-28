import type { Backend, EditorData, Snapshot } from '#lib/types/index.js';
import { goto } from '$app/navigation';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { appState } from './app-state.svelte.js';
import { editorState } from './editor-state.svelte.js';
import { openEditor, openPage } from './navigation.js';

const at = vi.hoisted(() => ({ page: { url: new URL('http://localhost/') } }));
vi.mock('$app/state', () => at);
vi.mock('$app/navigation', () => ({
  goto: vi.fn(async (path: string) => {
    at.page.url = new URL(path, 'http://localhost/');
  }),
}));

const data = (id: string): EditorData => ({ id, name: id, params: [], controls: [], presets: [] });
const wearing = (id: string | null) => {
  appState.snapshot = { avatar: id && { id, name: id, loaded: true } } as Snapshot;
};
/** A call that answers when the test says so. */
function later<T>() {
  let answer = (_: T) => {};
  const promise = new Promise<T>((resolve) => (answer = resolve));
  return { promise, answer: (value: T) => answer(value) };
}

describe('navigation', () => {
  const api = { editor: vi.fn(), avatars: vi.fn(), vrcxdRefresh: vi.fn(), vrcxdNote: vi.fn() };
  const confirm = vi.fn();

  beforeEach(() => {
    api.editor.mockReset().mockImplementation(async (id: string) => data(id));
    api.avatars.mockReset().mockResolvedValue([]);
    api.vrcxdRefresh.mockReset().mockResolvedValue(null);
    api.vrcxdNote.mockReset().mockResolvedValue('');
    appState.api = api as unknown as Backend;
    vi.mocked(goto).mockClear();
    vi.stubGlobal('confirm', confirm.mockReset().mockReturnValue(true));
    at.page.url = new URL('http://localhost/');
    editorState.editing = null;
    editorState.dirty = false;
    wearing('avtr_worn');
  });

  it('leaves no history behind, and focus where it is', async () => {
    await openPage('/audio');
    expect(goto).toHaveBeenCalledExactlyOnceWith('/audio', { replace: true, reset: false });
  });

  it('opens the avatar you wear when you come from another page', async () => {
    await openPage('/presets');
    expect(editorState.editing?.id).toBe('avtr_worn');
    expect(at.page.url.pathname).toBe('/presets');
  });

  it('keeps the avatar you picked between Edit toggles and Presets', async () => {
    await openEditor('avtr_abc', '/toggles');
    await openPage('/presets');
    expect(editorState.editing?.id).toBe('avtr_abc');
    expect(api.editor).toHaveBeenCalledOnce();
  });

  it('comes back to unsaved changes without asking', async () => {
    await openEditor('avtr_abc', '/toggles');
    editorState.changed();
    await openPage('/audio');
    await openPage('/toggles');
    expect(editorState.editing?.id).toBe('avtr_abc');
    expect(editorState.dirty).toBe(true);
    expect(confirm).not.toHaveBeenCalled();
  });

  it('shows the empty page when you wear nothing', async () => {
    wearing(null);
    await openPage('/toggles');
    expect(api.editor).not.toHaveBeenCalled();
    expect(at.page.url.pathname).toBe('/toggles');
  });

  it('asks before throwing away changes', async () => {
    await openEditor('avtr_abc', '/toggles');
    editorState.changed();
    confirm.mockReturnValue(false);
    expect(await openEditor('avtr_def', '/toggles')).toBe(false);
    expect(editorState.editing?.id).toBe('avtr_abc');
    expect(editorState.dirty).toBe(true);
    confirm.mockReturnValue(true);
    expect(await openEditor('avtr_def', '/toggles')).toBe(true);
    expect(editorState.editing?.id).toBe('avtr_def');
    expect(editorState.dirty).toBe(false);
  });

  it('lets a click elsewhere cancel an avatar that is loading', async () => {
    const slow = later<EditorData>();
    api.editor.mockReturnValueOnce(slow.promise);
    const opening = openEditor('avtr_slow', '/toggles');
    expect(editorState.loading).toBe(true);
    await openPage('/audio');
    expect(editorState.loading).toBe(false);
    slow.answer(data('avtr_slow'));
    expect(await opening).toBe(false);
    expect(editorState.editing).toBeNull();
    expect(at.page.url.pathname).toBe('/audio');
  });

  it('shows only the last avatar you picked, and stays locked until it is there', async () => {
    const first = later<EditorData>();
    const second = later<EditorData>();
    api.editor.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    const openings = [openEditor('avtr_1', '/toggles'), openEditor('avtr_2', '/toggles')];
    first.answer(data('avtr_1'));
    expect(await openings[0]).toBe(false);
    expect(editorState.loading).toBe(true);
    second.answer(data('avtr_2'));
    expect(await openings[1]).toBe(true);
    expect(editorState.loading).toBe(false);
    expect(editorState.editing?.id).toBe('avtr_2');
  });

  it('reads the avatars before showing them, unless you clicked on', async () => {
    const slow = later<[]>();
    api.avatars.mockReturnValueOnce(slow.promise);
    const opening = openPage('/avatars');
    await openPage('/themes');
    slow.answer([]);
    await opening;
    expect(at.page.url.pathname).toBe('/themes');
    expect(api.vrcxdRefresh).not.toHaveBeenCalled();
    await openPage('/avatars');
    expect(at.page.url.pathname).toBe('/avatars');
    expect(api.vrcxdRefresh).toHaveBeenCalledOnce();
  });

  it('is quiet about a page a newer click replaced, but not about one that failed', async () => {
    vi.mocked(goto).mockRejectedValueOnce(new Error('no such page'));
    await expect(openPage('/audio')).rejects.toThrow('no such page');
    const aborted = later<void>();
    vi.mocked(goto).mockReturnValueOnce(
      aborted.promise.then(() => Promise.reject(new Error('navigation aborted')))
    );
    const first = openPage('/audio');
    await openPage('/themes');
    aborted.answer();
    await expect(first).resolves.toBeUndefined();
  });
});
