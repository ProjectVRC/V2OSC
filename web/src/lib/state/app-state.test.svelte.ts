import type { Backend, Snapshot } from '#lib/types/index.js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { appState } from './app-state.svelte.js';

const events = vi.hoisted(() => ({
  send: (_payload: unknown): void => {},
  stop: vi.fn(),
}));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (_name: string, handler: (event: { payload: unknown }) => void) => {
    events.send = (payload) => handler({ payload });
    return events.stop;
  }),
}));

let seq = 0;
const snapshot = (heard: string) => ({ heard, seq: ++seq }) as Snapshot;
const providers = { stt: '', tts: '', localWhisper: true, vrcxd: { origin: '', problem: '' } };
const api = {
  adoptAliases: vi.fn(),
  providers: vi.fn(),
  state: vi.fn(),
  setSetting: vi.fn(),
};

describe('appState', () => {
  beforeEach(() => {
    localStorage.clear();
    events.stop.mockClear();
    api.adoptAliases.mockReset().mockResolvedValue(undefined);
    api.providers.mockReset().mockResolvedValue(providers);
    api.state.mockReset().mockResolvedValue(snapshot('first'));
    api.setSetting.mockReset().mockResolvedValue(true);
    appState.api = api as unknown as Backend;
    appState.snapshot = null;
    appState.failed = '';
  });

  it('starts with the providers and the first snapshot, then follows the events', async () => {
    const stop = await appState.start();
    expect(appState.providers).toEqual(providers);
    expect(appState.current.heard).toBe('first');
    expect(api.adoptAliases).not.toHaveBeenCalled();
    events.send(snapshot('second'));
    expect(appState.current.heard).toBe('second');
    stop();
    expect(events.stop).toHaveBeenCalledOnce();
  });

  it('hands over the voice names early versions kept in the browser, once', async () => {
    localStorage.setItem('alias:avtr_abc', 'fox, foxy');
    localStorage.setItem('alias:avtr_def', '');
    localStorage.setItem('other', 'stays');
    await appState.start();
    expect(api.adoptAliases).toHaveBeenCalledExactlyOnceWith({
      avtr_abc: 'fox, foxy',
      avtr_def: '',
    });
    // The first snapshot has them already.
    expect(api.adoptAliases).toHaveBeenCalledBefore(api.state);
    expect(Object.keys(localStorage)).toEqual(['other']);
  });

  it('starts without those names when they could not be saved, and keeps them', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    localStorage.setItem('alias:avtr_abc', 'fox');
    api.adoptAliases.mockRejectedValue('The disk is full');
    await appState.start();
    expect(appState.current.heard).toBe('first');
    expect(appState.failed).toBe('');
    expect(error).toHaveBeenCalledWith('The disk is full');
    expect(localStorage.getItem('alias:avtr_abc')).toBe('fox');
    error.mockRestore();
  });

  it('says why it could not start', async () => {
    api.providers.mockRejectedValue('No profile');
    await expect(appState.start()).rejects.toBe('No profile');
    expect(appState.failed).toBe('No profile');
    expect(events.stop).toHaveBeenCalledOnce();
  });

  it('drops an answer that a newer event or a newer answer overtook', async () => {
    await appState.start();
    const [old, older] = [snapshot('old'), snapshot('older')];
    let answer = (_: Snapshot) => {};
    api.state.mockReturnValueOnce(new Promise<Snapshot>((resolve) => (answer = resolve)));
    const slow = appState.refresh();
    events.send(snapshot('event'));
    answer(old);
    await slow;
    expect(appState.current.heard).toBe('event');

    api.state.mockReturnValueOnce(new Promise<Snapshot>((resolve) => (answer = resolve)));
    const first = appState.refresh();
    api.state.mockResolvedValueOnce(snapshot('second answer'));
    await appState.refresh();
    answer(older);
    await first;
    expect(appState.current.heard).toBe('second answer');
  });

  it('shows how things are after a failure too, without throwing', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    api.setSetting.mockRejectedValue('The disk is full');
    api.state.mockResolvedValue(snapshot('still the old wake word'));
    expect(await appState.setSetting('wake', 'robot')).toBe(false);
    expect(appState.current.heard).toBe('still the old wake word');
    api.state.mockRejectedValue('gone');
    expect(await appState.act(async () => {})).toBe(true);
    expect(error).toHaveBeenLastCalledWith('gone');
    error.mockRestore();
  });

  it('shows a setting right after it is saved', async () => {
    expect(await appState.setSetting('wake', 'robot')).toBe(true);
    expect(api.setSetting).toHaveBeenCalledWith('wake', 'robot');
    expect(api.state).toHaveBeenCalledOnce();
  });
});
