import Thumbnail from '#lib/components/Thumbnail.svelte';
import type { Backend, Snapshot } from '#lib/types/index.js';
import { render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { appState } from './app-state.svelte.js';
import { picturesState } from './pictures-state.svelte.js';

describe('picturesState', () => {
  const picture = vi.fn();
  const reads = (vrcxReads: number) => {
    appState.snapshot = { vrcxReads } as Snapshot;
  };
  beforeEach(() => {
    picture.mockReset().mockResolvedValue('blob:fox');
    appState.api = { picture } as unknown as Backend;
    picturesState.clear();
    reads(0);
  });

  it('asks for each picture once', async () => {
    await Promise.all([picturesState.load('avtr_abc'), picturesState.load('avtr_abc')]);
    await picturesState.load('avtr_abc');
    await picturesState.load('');
    expect(picture).toHaveBeenCalledOnce();
    expect(picturesState.get('avtr_abc')).toBe('blob:fox');
  });

  it('asks again later when there was none, or it failed', async () => {
    picture.mockResolvedValueOnce(null).mockRejectedValueOnce('offline');
    await picturesState.load('avtr_abc');
    await picturesState.load('avtr_abc');
    expect(picturesState.get('avtr_abc')).toBeUndefined();
    await picturesState.load('avtr_abc');
    expect(picturesState.get('avtr_abc')).toBe('blob:fox');
  });

  it('forgets everything when the source changes, also what is on its way', async () => {
    let answer = (_: string) => {};
    picture.mockReturnValueOnce(new Promise<string>((resolve) => (answer = resolve)));
    const old = picturesState.load('avtr_abc');
    picturesState.clear();
    const fresh = picturesState.load('avtr_abc');
    answer('blob:old');
    await Promise.all([old, fresh]);
    expect(picturesState.get('avtr_abc')).toBe('blob:fox');
  });

  it('asks again for what is on the page once VRCX has been read', async () => {
    picture.mockResolvedValueOnce(null);
    render(Thumbnail, { id: 'avtr_abc' });
    await tick();
    for (let i = 0; i < 3; i++) {
      reads(0); // snapshots come all the time
      await tick();
    }
    expect(picture).toHaveBeenCalledOnce();
    reads(1);
    await vi.waitFor(() =>
      expect(document.querySelector('.thumb')).toHaveAttribute('src', 'blob:fox')
    );
    reads(2);
    await tick();
    expect(picture).toHaveBeenCalledTimes(2);
  });

  it('asks again when shown anew, and not while it stays on the page', async () => {
    vi.useFakeTimers();
    try {
      picture.mockResolvedValueOnce(null);
      const shown = render(Thumbnail, { id: 'avtr_abc' });
      await vi.advanceTimersByTimeAsync(24 * 3600 * 1000);
      expect(picture).toHaveBeenCalledOnce();
      shown.unmount();
      render(Thumbnail, { id: 'avtr_abc' });
      await vi.advanceTimersByTimeAsync(0);
      expect(picture).toHaveBeenCalledTimes(2);
      expect(document.querySelector('.thumb')).toHaveAttribute('src', 'blob:fox');
    } finally {
      vi.useRealTimers();
    }
  });

  it('asks again when VRCX was read while it waited for nothing', async () => {
    let answer = (_: string | null) => {};
    picture.mockReturnValueOnce(new Promise<string | null>((resolve) => (answer = resolve)));
    const loading = picturesState.load('avtr_abc');
    reads(1);
    answer(null);
    await loading;
    expect(picturesState.get('avtr_abc')).toBe('blob:fox');
  });
});
