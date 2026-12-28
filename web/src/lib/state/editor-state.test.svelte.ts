import EditorHeader from '#lib/components/EditorHeader.svelte';
import type { Backend, Control, EditorData, Preset, SaveReply } from '#lib/types/index.js';
import { render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { appState } from './app-state.svelte.js';
import { editorState } from './editor-state.svelte.js';

const control = (param: string, more: Partial<Control> = {}): Control => ({
  param,
  name: param,
  also: [],
  menu: 'Clothes',
  ...more,
});
const preset = (name: string, more: Partial<Preset> = {}): Preset => ({
  name,
  also: [],
  steps: [{ param: 'Hat', value: true }],
  ...more,
});
const data = (id = 'avtr_abc'): EditorData => ({
  id,
  name: 'Fox',
  params: [],
  controls: [control('Hat'), control('Coat')],
  presets: [preset('beach'), preset('beach', { global: true })],
});

describe('editorState', () => {
  const api = { editor: vi.fn(), avatars: vi.fn(), save: vi.fn(), picture: async () => null };
  const alert = vi.fn();

  beforeEach(async () => {
    api.editor.mockReset().mockImplementation(async (id: string) => data(id));
    api.avatars.mockReset().mockResolvedValue([]);
    api.save.mockReset().mockImplementation(async (id: string) => ({
      ok: true,
      warning: '',
      editor: data(id),
    }));
    appState.api = api as unknown as Backend;
    vi.stubGlobal('alert', alert.mockReset());
    editorState.dirty = false;
    await editorState.open('avtr_abc');
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('saves plain copies and swaps in what was saved, keeping your selection', async () => {
    vi.useFakeTimers();
    const editing = editorState.editing!;
    editorState.selectedControl = editing.controls[1];
    editorState.selectedPreset = editing.presets[1];
    editing.presets[1].name = ' beach ';
    editorState.changed({ dragged: true });
    editorState.deletedShared('Old');
    await editorState.save();

    const [id, controls, presets, actions] = api.save.mock.lastCall!;
    expect(id).toBe('avtr_abc');
    expect(structuredClone(controls)).toEqual(data().controls);
    expect(presets[1].name).toBe(' beach ');
    const shown = [
      { param: 'Hat', name: 'Hat' },
      { param: 'Coat', name: 'Coat' },
    ];
    expect(actions).toEqual({ dragged: true, presets_dragged: false, deleted: ['Old'], shown });
    expect(editorState.dirty).toBe(false);
    expect(editorState.editing).not.toBe(editing);
    expect(editorState.selectedControl).toBe(editorState.editing!.controls[1]);
    expect(editorState.selectedPreset).toBe(editorState.editing!.presets[1]);
    expect(editorState.saveResult).toBe('saved');
    vi.advanceTimersByTime(2000);
    expect(editorState.saveResult).toBeNull();

    // What was done is only told once.
    await editorState.save();
    expect(api.save.mock.lastCall![3]).toEqual({
      dragged: false,
      presets_dragged: false,
      deleted: [],
      shown,
    });
  });

  it('tells a save what the rows were when you opened them, or last saved', async () => {
    const saved = data();
    saved.controls[0] = control('Hat', { name: 'cap', shared: true, source: 'VF1_Hat' });
    let answer = (_: SaveReply) => {};
    api.save.mockReturnValueOnce(new Promise<SaveReply>((resolve) => (answer = resolve)));
    editorState.editing!.controls[0].name = 'cap';
    editorState.changed();
    const saving = editorState.save();
    expect(api.save.mock.lastCall![3].shown[0]).toEqual({ param: 'Hat', name: 'Hat' });
    editorState.changed(); // meanwhile, so the page keeps its own rows
    answer({ ok: true, warning: '', editor: saved });
    await saving;
    await editorState.save();
    const first = { param: 'Hat', name: 'cap', source: 'VF1_Hat' };
    expect(api.save.mock.lastCall![3].shown[0]).toEqual(first);
  });

  it('keeps a change made during a save', async () => {
    let answer = (_: SaveReply) => {};
    api.save.mockReturnValueOnce(new Promise<SaveReply>((resolve) => (answer = resolve)));
    editorState.changed({ dragged: true });
    const saving = editorState.save();
    expect(editorState.saving).toBe(true);
    editorState.editing!.controls[0].name = 'cap';
    editorState.changed();
    answer({ ok: true, warning: '', editor: data() });
    await saving;
    expect(editorState.saving).toBe(false);
    expect(editorState.dirty).toBe(true);
    expect(editorState.editing!.controls[0].name).toBe('cap');
    await editorState.save();
    expect(api.save.mock.lastCall![3].dragged).toBe(true);
  });

  it('keeps everything when saving fails, and says so beside the Save button', async () => {
    render(EditorHeader, { current: editorState.editing!, path: '/toggles' });
    editorState.changed({ presets_dragged: true });
    api.save.mockRejectedValueOnce('The disk is full');
    await editorState.save();
    expect(editorState.dirty).toBe(true);
    await vi.waitFor(() => {
      expect(screen.getByRole('button')).toHaveTextContent("Couldn't save");
      expect(document.querySelector('#savenote')).toHaveTextContent(
        "Couldn't save: The disk is full. Your changes are still here, so try again."
      );
    });
    expect(alert).not.toHaveBeenCalled();
    await editorState.save();
    expect(api.save.mock.lastCall![3].presets_dragged).toBe(true);
  });

  it('tells you about a failed save also when you left the page', async () => {
    const { unmount } = render(EditorHeader, { current: editorState.editing!, path: '/toggles' });
    editorState.note = 'Something about this page';
    unmount();
    expect(editorState.note).toBe('');
    editorState.changed();
    api.save.mockResolvedValueOnce({ ok: false, warning: 'Changed elsewhere.' });
    await editorState.save();
    expect(alert).toHaveBeenCalledExactlyOnceWith('Changed elsewhere.');
  });

  it('does not save a control without a name or something to control', async () => {
    editorState.editing!.controls.push(control('', { name: 'x', custom: true }));
    await editorState.save();
    expect(alert).toHaveBeenLastCalledWith(
      'Each control you added needs a name and something to control.'
    );
    expect(api.save).not.toHaveBeenCalled();
    // Removed ones don't matter.
    editorState.editing!.controls[2].removed = true;
    await editorState.save();
    expect(api.save).toHaveBeenCalledOnce();
  });

  it('selects an unfinished preset instead of saving', async () => {
    const { presets } = editorState.editing!;
    presets.push(preset('elsewhere only', { steps: [], global: true, elsewhere: [] }));
    await editorState.save();
    expect(alert).toHaveBeenLastCalledWith(
      'Each preset needs a name and at least one thing to change.'
    );
    expect(editorState.selectedPreset).toBe(presets[2]);
    expect(api.save).not.toHaveBeenCalled();
    presets[2].elsewhere!.push({ param: 'Tail', value: true });
    await editorState.save();
    expect(api.save).toHaveBeenCalledOnce();
  });

  it('forgets a selection the saved copy does not have', () => {
    editorState.selectedControl = editorState.editing!.controls[0];
    editorState.selectedPreset = editorState.editing!.presets[0];
    editorState.adopt({ ...data(), controls: [], presets: [preset('beach', { global: true })] });
    expect(editorState.selectedControl).toBeNull();
    expect(editorState.selectedPreset).toBeNull();
  });

  it('keeps the values of an avatar that is opened again', async () => {
    editorState.readings = { '/hat': true };
    await editorState.open('avtr_abc');
    expect(editorState.readings).toEqual({ '/hat': true });
    await editorState.open('avtr_def');
    expect(editorState.readings).toBeNull();
  });

  it('says when the avatar cannot be read', async () => {
    api.editor.mockResolvedValueOnce(null);
    expect(await editorState.open('avtr_def')).toBe(true);
    expect(editorState.editing).toBeNull();
    expect(editorState.error).toBe(
      "Couldn't read that avatar's file. Switch to it in VRChat, then try again."
    );
  });

  it('unlocks the page when reading fails', async () => {
    api.editor.mockRejectedValueOnce('no');
    await expect(editorState.open('avtr_def')).rejects.toBe('no');
    expect(editorState.loading).toBe(false);
    expect(editorState.editing?.id).toBe('avtr_abc');
  });
});
