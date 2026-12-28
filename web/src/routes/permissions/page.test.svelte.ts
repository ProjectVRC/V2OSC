import { appState } from '#lib/state/app-state.svelte.js';
import { editorState } from '#lib/state/editor-state.svelte.js';
import { libraryState } from '#lib/state/library-state.svelte.js';
import { picturesState } from '#lib/state/pictures-state.svelte.js';
import type { Backend, SetupSummary, Snapshot, VrcxStatus } from '#lib/types/index.js';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const none = { added: 0, conflicts: 0 };
const SUMMARY: SetupSummary = {
  avatars: 1,
  added: 1,
  conflicts: 1,
  changed: 1,
  reserved: 0,
  clashing: 0,
  automatic: 0,
  counts: {
    aliases: none,
    controls: none,
    presets: { added: 1, conflicts: 1 },
    menus: none,
    renames: none,
    layouts: none,
  },
};

const NO_VRCX: VrcxStatus = {
  path: null,
  installed: false,
  problem: '',
  chosen: false,
  text: '',
};

let settings: Record<string, unknown>;
let avatar: Snapshot['avatar'];
let status: VrcxStatus;
const take = () => ({ settings, avatar, importedFrom: null }) as unknown as Snapshot;
const api = {
  setSetting: vi.fn(),
  state: () => Promise.resolve(take()),
  vrcxStatus: vi.fn(),
  vrcxdNote: vi.fn(),
  vrcxdRefresh: vi.fn(),
  chooseVrcx: vi.fn(),
  choosePython: vi.fn(),
  importPython: vi.fn(),
  exportSetup: vi.fn(),
  readSetup: vi.fn(),
  applySetup: vi.fn(),
};
const reload = vi.fn();
const button = (name: string) => screen.getByRole('button', { name });
const toggle = (name: string) => screen.getByRole('switch', { name });
const open = async () => {
  render(Page);
  await screen.findByText('VRCX location');
};
const vrcxd = (origin: string, problem = '') => {
  appState.providers = { stt: '', tts: '', localWhisper: true, vrcxd: { origin, problem } };
};

beforeEach(() => {
  vi.resetAllMocks();
  api.setSetting.mockImplementation((key: string, value: unknown) => {
    settings = { ...settings, [key]: value };
    return Promise.resolve(true);
  });
  settings = { fix_files: false, use_vrcx: true, use_vrcxd: false };
  avatar = { id: 'avtr_abc', name: 'Fox', loaded: true };
  status = {
    ...NO_VRCX,
    chosen: false,
    text: 'VRCX database: C:\\VRCX.sqlite3',
    path: 'C:\\VRCX.sqlite3',
  };
  api.vrcxStatus.mockImplementation(() => Promise.resolve(status));
  api.vrcxdNote.mockResolvedValue('');
  appState.snapshot = take();
  appState.api = api as unknown as Backend;
  vrcxd('');
  editorState.dirty = false;
  libraryState.vrcxdNote = '';
  vi.spyOn(picturesState, 'clear');
  vi.stubGlobal('location', { reload });
});
afterEach(() => vi.unstubAllGlobals());

describe('Permissions', () => {
  it('gets the pictures again when their source changes', async () => {
    await open();
    await userEvent.click(toggle('Fix colour-coded menus'));
    expect(api.setSetting).toHaveBeenCalledWith('fix_files', true);
    await waitFor(() => expect(api.vrcxStatus).toHaveBeenCalledTimes(2));
    expect(picturesState.clear).not.toHaveBeenCalled();

    status = { ...NO_VRCX, chosen: false, text: 'VRCX is on this PC.' };
    await userEvent.click(toggle('Use VRCX for pictures and upload dates'));
    expect(await screen.findByText('VRCX is on this PC.')).toBeInTheDocument();
    expect(picturesState.clear).toHaveBeenCalledOnce();
    expect(button('Choose file…')).toBeDisabled();
  });

  it('looks at VRCX again when its database has been read, not with every snapshot', async () => {
    status = { ...NO_VRCX, text: 'Not found' };
    await open();
    status = { ...NO_VRCX, path: 'C:\\VRCX.sqlite3', text: 'Found it.' };
    appState.snapshot = { ...take(), vrcxReads: 0 };
    await waitFor(() => expect(screen.getByText('Found it.')).toBeInTheDocument());
    const asked = api.vrcxStatus.mock.calls.length;
    appState.snapshot = { ...take(), vrcxReads: 0 };
    await tick();
    expect(api.vrcxStatus).toHaveBeenCalledTimes(asked);
  });

  it('still opens when VRCX cannot be asked', async () => {
    api.vrcxStatus.mockRejectedValue('No answer');
    await open();
    expect(screen.getByText('No answer')).toBeInTheDocument();
  });

  it('lets you choose the VRCX database', async () => {
    status = { ...NO_VRCX, chosen: false, text: 'Not found' };
    await open();
    expect(screen.getByText('No database found. Choose it here.')).toBeInTheDocument();
    expect(button('Find automatically')).toBeDisabled();

    api.chooseVrcx.mockResolvedValueOnce('Not a VRCX database');
    await userEvent.click(button('Choose file…'));
    expect(await screen.findByText('Not a VRCX database')).toBeInTheDocument();
    expect(picturesState.clear).not.toHaveBeenCalled();

    api.chooseVrcx.mockResolvedValueOnce(null);
    await userEvent.click(button('Choose file…'));
    expect(screen.getByText('Not a VRCX database')).toBeInTheDocument();

    api.chooseVrcx.mockResolvedValueOnce('');
    status = { ...NO_VRCX, chosen: true, text: 'VRCX database: D:\\mine', path: 'D:\\mine' };
    await userEvent.click(button('Choose file…'));
    expect(await screen.findByText('VRCX database: D:\\mine')).toBeInTheDocument();
    expect(screen.queryByText('Not a VRCX database')).toBeNull();
    expect(picturesState.clear).toHaveBeenCalledOnce();

    api.chooseVrcx.mockResolvedValueOnce('');
    await userEvent.click(button('Find automatically'));
    expect(api.chooseVrcx).toHaveBeenLastCalledWith(true);
  });

  it('shows VRCXD only when it is set up, and what it is doing', async () => {
    await open();
    expect(document.querySelector('#vrcxd-note')).toBeNull();
    vrcxd('https://vrcxd.test');
    await tick();
    api.vrcxdNote.mockResolvedValueOnce('Reading…').mockResolvedValueOnce('Read 3 avatars.');
    let finish: (list: null) => void = () => {};
    api.vrcxdRefresh.mockReturnValueOnce(new Promise<null>((done) => (finish = done)));
    await userEvent.click(toggle('Use VRCXD'));
    expect(api.setSetting).toHaveBeenCalledWith('use_vrcxd', true);
    expect(await screen.findByText('Reading…')).toHaveAttribute('id', 'vrcxd-note');
    finish(null);
    expect(await screen.findByText('Read 3 avatars.')).toBeInTheDocument();
    await userEvent.click(toggle('Use VRCXD'));
    await waitFor(() => expect(document.querySelector('#vrcxd-note')?.textContent).toBe(''));
    expect(api.vrcxdRefresh).toHaveBeenCalledOnce();
  });

  it('has no VRCXD switch when its address is wrong', async () => {
    vrcxd('', 'The address needs HTTPS');
    await open();
    expect(screen.getByText("Can't use it. The address needs HTTPS.")).toBeInTheDocument();
    expect(screen.queryByRole('switch', { name: 'Use VRCXD' })).toBeNull();
  });
});

describe('importing from Python', () => {
  it('asks first, then imports and starts afresh', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    api.choosePython.mockResolvedValue({ setups: 4, importedFrom: 'D:\\old' });
    await open();
    await userEvent.click(button('Import Python settings…'));
    await waitFor(() =>
      expect(confirm).toHaveBeenCalledWith(
        'Import 4 avatar setups and settings from D:\\old? This replaces the Rust profile after saving a backup. Unsaved edits will be lost.'
      )
    );
    expect(api.importPython).not.toHaveBeenCalled();
    confirm.mockReturnValue(true);
    await userEvent.click(button('Import Python settings…'));
    await waitFor(() => expect(reload).toHaveBeenCalledOnce());
    expect(api.importPython).toHaveBeenCalledOnce();
  });

  it('does nothing when you cancel, and says what went wrong', async () => {
    const confirm = vi.spyOn(window, 'confirm');
    api.choosePython.mockResolvedValueOnce(null);
    await open();
    await userEvent.click(button('Import Python settings…'));
    expect(confirm).not.toHaveBeenCalled();
    api.choosePython.mockRejectedValueOnce('No settings.json there');
    await userEvent.click(button('Import Python settings…'));
    expect(await screen.findByText('No settings.json there')).toBeInTheDocument();
    expect(reload).not.toHaveBeenCalled();
  });
});

describe('sharing a setup', () => {
  it('exports everything or one avatar, also after you changed out of it', async () => {
    await open();
    api.exportSetup.mockResolvedValue('Saved D:\\setup.json');
    await userEvent.click(button('Export…'));
    expect(api.exportSetup).toHaveBeenLastCalledWith('');
    expect(await screen.findByText('Saved D:\\setup.json')).toBeInTheDocument();

    const which = screen.getByLabelText('What to export');
    await userEvent.selectOptions(which, 'Only Fox');
    avatar = null;
    appState.snapshot = take();
    await tick();
    expect(which).toHaveDisplayValue('Only Fox');
    editorState.dirty = true;
    await userEvent.click(button('Export…'));
    expect(api.exportSetup).toHaveBeenLastCalledWith('avtr_abc');
    expect(
      await screen.findByText("Saved D:\\setup.json. Your unsaved edits aren't in it.")
    ).toBeInTheDocument();

    api.exportSetup.mockRejectedValue('Disk full');
    await userEvent.click(button('Export…'));
    expect(await screen.findByText('Disk full')).toBeInTheDocument();
  });

  const openImport = async (summary: SetupSummary | null) => {
    api.readSetup.mockResolvedValue(summary);
    await open();
    await userEvent.click(button('Import…'));
    await tick();
    return document.querySelector<HTMLDialogElement>('#import-setup');
  };
  const cancel = () => new Event('cancel', { cancelable: true });

  it('opens nothing when you cancel the file', async () => {
    expect(await openImport(null)).toBeNull();
  });

  it('cannot be closed while importing, and starts afresh afterwards', async () => {
    const dialog = (await openImport(SUMMARY))!;
    expect(screen.getByText('1 new, 1 different from yours')).toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText('Where they differ'), 'replace');
    let finish: (reply: unknown) => void = () => {};
    api.applySetup.mockReturnValue(new Promise((done) => (finish = done)));

    expect(await fireEvent(dialog, cancel())).toBe(true);
    await userEvent.click(button('Import'));
    expect(api.applySetup).toHaveBeenCalledExactlyOnceWith('replace');
    expect(button('Cancel')).toBeDisabled();
    expect(button('Import')).toBeDisabled();
    expect(await fireEvent(dialog, cancel())).toBe(false);
    expect(await fireEvent.keyDown(dialog, { key: 'Escape' })).toBe(false);

    finish({ summary: SUMMARY, backup: 'profile-1.json', paused: true });
    expect(await screen.findByText('Added 1, replaced 1.')).toBeInTheDocument();
    expect(screen.getByText('Listening is paused. Press Resume to go on.')).toBeInTheDocument();
    expect(
      screen.getByText('Your old profile is saved as profile-1.json in %LOCALAPPDATA%\\V2OSC-Rust.')
    ).toBeInTheDocument();
    expect(reload).not.toHaveBeenCalled();
    await userEvent.click(button('Close'));
    expect(reload).toHaveBeenCalledOnce();
  });

  it('stays open with your choice when it fails, and closing changes nothing', async () => {
    await openImport(SUMMARY);
    api.applySetup.mockRejectedValue('Disk full');
    await userEvent.click(button('Import'));
    expect(
      await screen.findByText("Couldn't import: Disk full. Nothing was changed.")
    ).toBeInTheDocument();
    expect(button('Import')).toBeEnabled();
    await userEvent.click(button('Cancel'));
    expect(document.querySelector('#import-setup')).toBeNull();
    expect(reload).not.toHaveBeenCalled();
  });

  it('has nothing to import when all of it differs and you keep yours', async () => {
    await openImport({ ...SUMMARY, added: 0 });
    expect(button('Import')).toBeDisabled();
    await userEvent.selectOptions(screen.getByLabelText('Where they differ'), 'replace');
    expect(button('Import')).toBeEnabled();
  });
});
