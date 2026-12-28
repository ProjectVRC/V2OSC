import { appState } from '#lib/state/app-state.svelte.js';
import { editorState } from '#lib/state/editor-state.svelte.js';
import type { Backend, Control, EditorData, Preset, Snapshot } from '#lib/types/index.js';
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => path }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/presets') } }));

let avatars = 0;
let ID = '';

const control = (param: string, type: Control['type'], more: Partial<Control> = {}): Control => ({
  param,
  name: param,
  type,
  also: [],
  menu: 'Clothes',
  ...more,
});
const preset = (name: string, more: Partial<Preset> = {}): Preset => ({
  name,
  also: [],
  steps: [],
  ...more,
});
const beach = () => preset('beach', { also: ['sea'], steps: [{ param: 'Hat', value: true }] });

const api = {
  picture: vi.fn(async () => null),
  currentValues: vi.fn(),
  applyPreset: vi.fn(),
  save: vi.fn(),
};

const wear = (id: string | null) =>
  (appState.snapshot = {
    avatar: id && { id, name: 'Fox', loaded: true },
    settings: { wake: 'computer' },
  } as unknown as Snapshot);

function open(presets: Preset[], controls?: Control[]) {
  editorState.editing = {
    id: ID,
    name: 'Fox',
    params: [],
    controls: controls ?? [
      control('Hat', 'Bool', { extra: ['Brim'] }),
      control('Glow', 'Float', { menu: 'Lights' }),
      control('Style', 'Int', { menu: 'Lights' }),
    ],
    presets,
  };
  return render(Page);
}
const editing = () => $state.snapshot(editorState.editing) as EditorData;
const rows = () => [...document.querySelectorAll<HTMLElement>('.cat.preset')];
const names = () => rows().map((r) => r.querySelector('.line span')!.textContent);
const chosen = () => document.querySelector('.cat.preset.on .line span')?.textContent;
const stepRow = (name: string) =>
  screen.getByText(name, { selector: '.steprow > span' }).parentElement!;
const box = (name: string) => within(stepRow(name)).getByRole<HTMLInputElement>('spinbutton');
const button = (name: string) => screen.getByRole('button', { name });

beforeEach(() => {
  // Which menus are open is remembered by avatar for as long as the program runs.
  ID = `avtr_test${++avatars}`;
  appState.api = api as unknown as Backend;
  wear(ID);
  Object.assign(editorState, {
    editing: null,
    selectedPreset: null,
    dirty: false,
    note: '',
    error: '',
    saveResult: null,
  });
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

it('says what to do without an avatar, or why it could not be read', async () => {
  render(Page);
  expect(screen.getByText('Pick an avatar on the Avatars page.')).toBeVisible();
  editorState.error = "Couldn't read it.";
  await tick();
  expect(screen.getByText("Couldn't read it.")).toBeVisible();
});

it('explains presets when there are none, and adds one', async () => {
  open([]);
  expect(document.querySelector('.pane.mid')!.textContent!.trim()).toBe(
    'A preset sets several things with one phrase. Press “+ New preset”, then say “computer,” and its phrase.'
  );
  await userEvent.click(button('+ New preset'));
  expect(chosen()).toBe('(unnamed)');
  expect(editing().presets).toEqual([{ name: '', also: [], steps: [] }]);
  expect(editorState.dirty).toBe(true);
});

it('selects the first preset, also after deleting the selected one', async () => {
  const confirm = vi.fn(() => false);
  vi.stubGlobal('confirm', confirm);
  open([beach(), preset('club', { global: true })]);
  expect(chosen()).toBe('beach');
  await userEvent.click(rows()[1]);
  expect(chosen()).toBe('club');
  // Drawing the selection mustn't wipe the class that dragging needs.
  expect(rows().every((r) => r.classList.contains('sortable'))).toBe(true);

  await userEvent.click(button('Delete'));
  expect(confirm).toHaveBeenCalledWith(
    'Delete the preset "club"? It\'s removed from every avatar when you press Save.'
  );
  expect(names()).toEqual(['beach', 'club']);
  confirm.mockReturnValue(true);
  await userEvent.click(button('Delete'));
  expect(names()).toEqual(['beach']);
  expect(chosen()).toBe('beach');
});

it('keeps the caret while you type phrases', async () => {
  open([beach()]);
  const phrase = screen.getByPlaceholderText<HTMLInputElement>('e.g. beach day');
  await userEvent.type(phrase, 'X', { initialSelectionStart: 2, initialSelectionEnd: 2 });
  expect(phrase).toHaveValue('beXach');
  expect(phrase.selectionStart).toBe(3);
  expect(phrase).toHaveFocus();
  expect(names()).toEqual(['beXach']);

  const others = screen.getByPlaceholderText<HTMLInputElement>('comma separated');
  await userEvent.type(others, ',a,,b', { initialSelectionStart: 1, initialSelectionEnd: 1 });
  expect(others).toHaveValue('s,a,,bea');
  expect(others.selectionStart).toBe(6);
  expect(others).toHaveFocus();
  expect(editing().presets[0].also).toEqual(['s', 'a', '', 'bea']);
});

it('shows the phrases of the preset you select', async () => {
  open([beach(), preset('club', { also: ['party', 'dance'] })]);
  await userEvent.type(screen.getByPlaceholderText('comma separated'), ',x');
  await userEvent.click(rows()[1]);
  expect(screen.getByPlaceholderText('comma separated')).toHaveValue('party, dance');
  await userEvent.click(rows()[0]);
  expect(screen.getByPlaceholderText('comma separated')).toHaveValue('sea, x');
});

it('sets and clears a toggle, and says so everywhere', async () => {
  open([preset('beach')]);
  const row = stepRow('Hat');
  const pick = (name: string) => within(row).getByRole('button', { name });
  const changes = () => row.closest('details')!.querySelector('.changes')!.textContent;
  expect(pick('No change')).toHaveClass('pick');
  await userEvent.click(pick('Off'));
  expect(pick('Off')).toHaveClass('pick', 'off');
  expect(row).toHaveClass('changed');
  expect(changes()).toBe('1 will change');
  expect(rows()[0].title).toBe('Turns off: Hat');
  expect(screen.getAllByText('Turns off: Hat')).toHaveLength(2);
  await userEvent.click(pick('No change'));
  expect(row).not.toHaveClass('changed');
  expect(changes()).toBe('');
  expect(editing().presets[0].steps).toEqual([]);
});

it('leaves a number as you type it, and keeps it within the limits', async () => {
  open([preset('beach'), preset('club')]);
  await userEvent.type(box('Glow'), '300');
  expect(box('Glow')).toHaveValue(300);
  expect(box('Glow')).toHaveFocus();
  await userEvent.type(box('Style'), '7');
  expect(editing().presets[0].steps).toEqual([
    { param: 'Glow', value: 1 },
    { param: 'Style', value: 7, int: true },
  ]);
  await userEvent.click(rows()[1]);
  expect(box('Glow')).toHaveValue(null);
  await userEvent.click(rows()[0]);
  expect(box('Glow')).toHaveValue(100);
  await userEvent.clear(box('Glow'));
  expect(editing().presets[0].steps).toEqual([{ param: 'Style', value: 7, int: true }]);
});

it('opens the menus a preset changes in a long list, and leaves them open', async () => {
  const many = Array.from({ length: 31 }, (_, i) => control(`T${i}`, 'Bool', { menu: 'Many' }));
  open([beach(), preset('club')], [control('Hat', 'Bool'), ...many]);
  const areOpen = () => [...document.querySelectorAll('details')].map((d) => d.open);
  expect(areOpen()).toEqual([true, false]);
  await userEvent.click(within(stepRow('Hat')).getByText('No change'));
  expect(areOpen()).toEqual([true, false]);
  await userEvent.click(rows()[1]);
  expect(areOpen()).toEqual([true, false]);
});

it('shows two controls for the same parameter', () => {
  open([beach()], [control('Hat', 'Bool'), control('Hat', 'Bool', { name: 'Cap', custom: true })]);
  expect(document.querySelectorAll('.steprow.changed')).toHaveLength(2);
});

it('duplicates below the original and selects the copy', async () => {
  open([beach(), preset('club')]);
  await userEvent.click(button('Duplicate'));
  expect(names()).toEqual(['beach', 'beach copy', 'club']);
  expect(chosen()).toBe('beach copy');
  expect(screen.getByPlaceholderText('comma separated')).toHaveValue('');
});

it('takes out steps for other avatars', async () => {
  const elsewhere = [
    { param: 'Wings', value: true },
    { param: 'Tail', value: 0.5 },
  ];
  open([preset('beach', { elsewhere })]);
  expect(screen.queryByText('Also set, for avatars that have them')).toBeNull();
  await userEvent.click(screen.getByRole('switch'));
  expect(rows()[0].querySelector('.tag')).toHaveTextContent('All');
  expect(rows()[0].title).toBe('Nothing on this avatar.');
  await userEvent.click(screen.getByText(/Wings on/));
  expect(editing().presets[0].elsewhere).toEqual([{ param: 'Tail', value: 0.5 }]);
});

it('tries a preset with the unsaved extras of every control', async () => {
  api.applyPreset.mockResolvedValueOnce({ ok: false, message: 'Wear it first' });
  open([beach()]);
  await userEvent.click(button('Try'));
  expect(api.applyPreset).toHaveBeenCalledWith(ID, 'beach', [{ param: 'Hat', value: true }], {
    Hat: ['Brim'],
    Glow: [],
    Style: [],
  });
  expect(document.querySelector('#savenote')!.textContent).toBe('Wear it first');
  api.applyPreset.mockResolvedValueOnce({ ok: true, message: 'Sent' });
  await userEvent.click(button('Try'));
  expect(button('Sent')).toBeVisible();
  expect(document.querySelector('#savenote')!.textContent).toBe('');
  expect(editorState.dirty).toBe(false);
});

it('makes one from what you are wearing, only while you wear it', async () => {
  const alert = vi.fn();
  vi.stubGlobal('alert', alert);
  open([beach()]);
  api.currentValues.mockResolvedValueOnce(null);
  await userEvent.click(button("+ From what I'm wearing"));
  expect(alert).toHaveBeenCalledWith('Wear this avatar first.');
  api.currentValues.mockResolvedValueOnce({ Hat: false, Glow: 0.5 });
  await userEvent.click(button("+ From what I'm wearing"));
  expect(names()).toEqual(['beach', '(unnamed)']);
  expect(chosen()).toBe('(unnamed)');
  expect(editing().presets[1].steps).toEqual([
    { param: 'Hat', value: false },
    { param: 'Glow', value: 0.5 },
  ]);
  wear(null);
  await tick();
  expect(button("+ From what I'm wearing")).toBeDisabled();
  expect(button("+ From what I'm wearing")).toHaveAttribute('title', 'Wear this avatar to use it');
  expect(button('Try')).toBeDisabled();
});

it('keeps the first preset selected when you drag it down, and saves that you dragged', async () => {
  open([beach(), preset('club', { steps: [{ param: 'Hat', value: false }] })]);
  rows().forEach((row) => {
    row.getBoundingClientRect = () => new DOMRect(0, rows().indexOf(row) * 40, 100, 40);
  });
  const mouse = { button: 0, buttons: 1, pointerId: 1 };
  await fireEvent.pointerDown(rows()[0], { ...mouse, clientY: 10 });
  await fireEvent.pointerMove(window, { ...mouse, clientY: 75 });
  await fireEvent.pointerUp(window, { ...mouse, buttons: 0, clientY: 75 });
  expect(names()).toEqual(['club', 'beach']);
  expect(chosen()).toBe('beach');

  // Letting go also swallows clicks until the next task.
  await new Promise((done) => setTimeout(done));
  api.save.mockResolvedValueOnce({ ok: true, warning: '', editor: editing() });
  await userEvent.click(button('Save'));
  expect(api.save.mock.calls[0][3]).toMatchObject({ presets_dragged: true });
  expect(chosen()).toBe('beach');
});

it('goes to the unfinished preset when you save', async () => {
  const alert = vi.fn();
  vi.stubGlobal('alert', alert);
  open([beach(), preset('club')]);
  editorState.changed();
  await tick();
  await userEvent.click(button('Save'));
  expect(alert).toHaveBeenCalledWith('Each preset needs a name and at least one thing to change.');
  expect(chosen()).toBe('club');
});
