import ResizeHandle from '#lib/components/ResizeHandle.svelte';
import type { Backend } from '#lib/types/index.js';
import { fireEvent, render } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { appState } from './app-state.svelte.js';
import { columnsState } from './columns-state.svelte.js';

describe('columnsState', () => {
  const setSetting = vi.fn();
  beforeEach(() => {
    setSetting.mockReset().mockResolvedValue(true);
    appState.api = { setSetting } as unknown as Backend;
    columnsState.load({});
  });

  it('hands the saved widths to the style sheet, without the ones that were never dragged', () => {
    columnsState.load({ nav: 200, editLeft: 0 });
    expect(columnsState.style).toBe('--w-nav:200px');
    columnsState.load({});
    expect(columnsState.style).toBe('');
  });

  it('keeps a column between its narrowest and widest, in whole pixels', async () => {
    columnsState.resize('nav', 20);
    columnsState.resize('editRight', 9999);
    columnsState.resize('presetLeft', 200.6);
    expect(columnsState.style).toBe('--w-nav:150px;--w-editRight:460px;--w-presetLeft:201px');
    await columnsState.keep();
    expect(setSetting).toHaveBeenCalledWith('widths', {
      nav: 150,
      editRight: 460,
      presetLeft: 201,
    });
  });

  it('drags, saves once when you let go, and goes back on a double click', async () => {
    const { getByRole } = render(ResizeHandle, { name: 'nav' });
    const handle = getByRole('separator');
    const column = document.createElement('aside');
    handle.before(column);
    Object.defineProperty(column, 'offsetWidth', { value: 200 });

    await fireEvent.pointerDown(handle, { button: 0, clientX: 200 });
    expect(handle).toHaveClass('on');
    await fireEvent.pointerMove(handle, { clientX: 230 });
    expect(columnsState.style).toBe('--w-nav:230px');
    expect(setSetting).not.toHaveBeenCalled();
    await fireEvent.pointerUp(handle);
    await fireEvent.lostPointerCapture(handle);
    expect(setSetting).toHaveBeenCalledOnce();
    expect(handle).not.toHaveClass('on');
    await fireEvent.pointerMove(handle, { clientX: 300 });
    expect(columnsState.style).toBe('--w-nav:230px');

    await fireEvent.dblClick(handle);
    expect(setSetting).toHaveBeenLastCalledWith('widths', {});
  });

  it('moves the line with the arrow keys, also for a column on its right', async () => {
    const { getByRole } = render(ResizeHandle, { name: 'editRight', side: 'after' });
    const handle = getByRole('separator');
    const column = document.createElement('div');
    handle.after(column);
    Object.defineProperty(column, 'offsetWidth', { value: 300 });
    await fireEvent.keyDown(handle, { key: 'ArrowLeft' });
    expect(columnsState.style).toBe('--w-editRight:316px');
    await fireEvent.keyDown(handle, { key: 'a' });
    expect(setSetting).toHaveBeenCalledOnce();
  });
});
