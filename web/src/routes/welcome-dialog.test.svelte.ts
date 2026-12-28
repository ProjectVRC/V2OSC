import { appState } from '#lib/state/app-state.svelte.js';
import type { Backend, Snapshot } from '#lib/types/index.js';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import WelcomeDialog from './welcome-dialog.svelte';

const snapshot = { settings: { fix_files: true, use_vrcx: false } } as unknown as Snapshot;
const setSetting = vi.fn();
const vrcxStatus = vi.fn();
beforeEach(() => {
  setSetting.mockReset().mockResolvedValue(true);
  vrcxStatus.mockReset().mockResolvedValue({ chosen: false, text: 'VRCX is on this PC.' });
  appState.snapshot = snapshot;
  appState.api = {
    setSetting,
    vrcxStatus,
    state: () => Promise.resolve(snapshot),
  } as unknown as Backend;
});

describe('WelcomeDialog', () => {
  it('starts from your permissions and saves what you tick', async () => {
    const onclose = vi.fn();
    render(WelcomeDialog, { onclose });
    const vrcx = await screen.findByLabelText(/Use VRCX for pictures.*VRCX is on this PC\./s);
    expect(vrcx).not.toBeChecked();
    expect(screen.getByLabelText(/Fix colour-coded menus/)).toBeChecked();
    expect(screen.getByRole('button', { name: 'Continue' })).toHaveFocus();
    await userEvent.click(vrcx);
    expect(setSetting).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }));
    await waitFor(() => expect(onclose).toHaveBeenCalledOnce());
    expect(setSetting.mock.calls).toEqual([
      ['fix_files', true],
      ['use_vrcx', true],
    ]);
  });

  it('is not shown again when you say so, also when closed with Escape', async () => {
    const onclose = vi.fn();
    render(WelcomeDialog, { onclose });
    await userEvent.click(await screen.findByLabelText("Don't show this again"));
    document.querySelector<HTMLDialogElement>('#welcome')!.close();
    await waitFor(() => expect(onclose).toHaveBeenCalledOnce());
    expect(setSetting).toHaveBeenLastCalledWith('skip_welcome', true);
  });

  it('says what is wrong with VRCX, and still opens when it cannot be asked', async () => {
    vrcxStatus.mockResolvedValue({ chosen: true, text: 'Text', problem: 'Moved away.' });
    const { unmount } = render(WelcomeDialog, { onclose: vi.fn() });
    expect(await screen.findByText(/from VRChat\. Moved away\.$/)).toBeInTheDocument();
    unmount();
    vrcxStatus.mockRejectedValue('No answer');
    render(WelcomeDialog, { onclose: vi.fn() });
    expect(await screen.findByText(/No answer$/)).toBeInTheDocument();
  });

  it('closes and saves the rest when one cannot be saved', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    setSetting.mockRejectedValueOnce('The disk is full');
    const onclose = vi.fn();
    render(WelcomeDialog, { onclose });
    await userEvent.click(await screen.findByLabelText("Don't show this again"));
    await userEvent.click(screen.getByRole('button', { name: 'Continue' }));
    await waitFor(() => expect(onclose).toHaveBeenCalledOnce());
    expect(setSetting.mock.calls.map(([key]) => key)).toEqual([
      'fix_files',
      'use_vrcx',
      'skip_welcome',
    ]);
    error.mockRestore();
  });
});
