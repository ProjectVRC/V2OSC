import type { Backend, LibraryAvatar } from '#lib/types/index.js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { appState } from './app-state.svelte.js';
import { libraryState } from './library-state.svelte.js';

const avatar = (id: string, author = '') => ({ id, voice: '', author }) as LibraryAvatar;

describe('libraryState', () => {
  const api = {
    avatars: vi.fn(),
    vrcxdRefresh: vi.fn(),
    vrcxdNote: vi.fn(),
    setVoiceName: vi.fn(),
  };
  beforeEach(async () => {
    api.avatars.mockReset().mockImplementation(async () => [avatar('avtr_abc')]);
    api.vrcxdRefresh.mockReset();
    api.vrcxdNote.mockReset();
    api.setVoiceName.mockReset().mockResolvedValue('Taken');
    appState.api = api as unknown as Backend;
    await libraryState.load();
  });

  it('says it is reading, then takes the new list and the last note', async () => {
    let answer = (_: LibraryAvatar[] | null) => {};
    api.vrcxdRefresh.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    api.vrcxdNote.mockResolvedValueOnce('Reading…').mockResolvedValueOnce('Read 1 avatar');
    const reading = libraryState.readVrcxd();
    await vi.waitFor(() => expect(libraryState.vrcxdNote).toBe('Reading…'));
    answer([avatar('avtr_abc', 'Someone')]);
    await reading;
    expect(libraryState.avatars[0].author).toBe('Someone');
    expect(libraryState.vrcxdNote).toBe('Read 1 avatar');
  });

  it('keeps the list when VRCXD has nothing new', async () => {
    api.vrcxdRefresh.mockResolvedValue(null);
    api.vrcxdNote.mockResolvedValue('');
    const before = libraryState.avatars;
    await libraryState.readVrcxd();
    expect(libraryState.avatars).toBe(before);
  });

  it('puts a voice name in the latest list too', async () => {
    const [old] = libraryState.avatars;
    await libraryState.load();
    expect(await libraryState.setVoiceName(old, 'fox')).toBe('Taken');
    expect(old.voice).toBe('fox');
    expect(libraryState.avatars[0]).not.toBe(old);
    expect(libraryState.avatars[0].voice).toBe('fox');
  });
});
