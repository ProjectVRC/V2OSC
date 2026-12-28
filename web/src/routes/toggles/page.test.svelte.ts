import { appState } from '#lib/state/app-state.svelte.js';
import { editorState } from '#lib/state/editor-state.svelte.js';
import type {
  Backend,
  Control,
  EditorData,
  Parameter,
  ParameterType,
  Snapshot,
} from '#lib/types/index.js';
import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const program = vi.hoisted(() => ({
  handlers: new Set<(addresses: string[] | null) => void>(),
}));
vi.mock('#lib/api/index.js', () => ({
  backend: {},
  on: async (_event: string, handler: (addresses: string[] | null) => void) => {
    program.handlers.add(handler);
    return () => program.handlers.delete(handler);
  },
}));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

const parameter = (param: string, label: string, type: ParameterType = 'Bool'): Parameter => ({
  param,
  key: param,
  index: 0,
  type,
  address: `/avatar/parameters/${param}`,
  label,
});
const control = (param: string, name: string, menu: string, more: Partial<Control> = {}) => ({
  param,
  name,
  also: [],
  menu,
  type: 'Bool' as const,
  address: `/avatar/parameters/${param}`,
  ...more,
});
const avatar = (...controls: Control[]): EditorData => ({
  id: 'avtr_abc',
  name: 'Demo',
  params: [
    parameter('Hat', 'Clothes › Hat'),
    parameter('Top', 'Clothes › Top'),
    parameter('Horns', 'Head › Horns'),
    parameter('Tail', 'Body › Tail'),
    parameter('Hue', 'Body › Hue', 'Float'),
  ],
  controls,
  presets: [],
});

let api: Record<string, ReturnType<typeof vi.fn>>;
const user = userEvent.setup();

beforeEach(() => {
  api = {
    picture: vi.fn(async () => null),
    save: vi.fn(async () => ({ ok: true, warning: '', editor: null })),
    defaults: vi.fn(),
    editor: vi.fn(),
    renameMenu: vi.fn(),
    tryParam: vi.fn(async () => 'Sent'),
    pickStart: vi.fn(async () => ''),
    pickStop: vi.fn(async () => {}),
  };
  appState.api = api as unknown as Backend;
  appState.snapshot = {
    settings: { wake: 'robot' },
    status: { game: true },
  } as unknown as Snapshot;
  vi.spyOn(window, 'confirm').mockReturnValue(true);
  vi.spyOn(window, 'alert').mockImplementation(() => {});
  editorState.dirty = false;
  editorState.note = editorState.error = editorState.category = '';
  editorState.readings = null;
  editorState.selectedControl = null;
  editorState.editing = avatar(
    control('Hat', 'Cap', 'Clothes'),
    control('Top', 'Top', 'Clothes'),
    control('Horns', 'Horns', 'Head')
  );
});
afterEach(() => {
  vi.restoreAllMocks();
  program.handlers.clear();
});

const button = (name: string | RegExp) => screen.getByRole('button', { name });
const pane = (name: string) => document.querySelector<HTMLElement>(`.pane.${name}`)!;
const rows = () => [...document.querySelectorAll('.item .name')].map((e) => e.textContent);
const selected = () => document.querySelector('.item.sel .name')?.textContent;
/** The separate texts, as UI Automation reads them. */
function texts(root: Element) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const found: string[] = [];
  while (walker.nextNode()) {
    const text = walker.currentNode.textContent!.trim();
    if (text) found.push(text);
  }
  return found;
}

it('says what to do when there is nothing to edit', async () => {
  editorState.editing = null;
  render(Page);
  expect(screen.getByText('Pick an avatar on the Avatars page.')).toBeInTheDocument();
  editorState.error = "Couldn't read that avatar's file.";
  await tick();
  expect(screen.getByText("Couldn't read that avatar's file.")).toBeInTheDocument();
});

it('shows name, type and value of each row as separate texts in that order', async () => {
  editorState.readings = { '/avatar/parameters/Hat': false, '/avatar/parameters/Top': true };
  render(Page);
  const read = () => [...document.querySelectorAll('.item')].map(texts);
  expect(read()).toEqual([
    ['Cap', 'Bool', 'Off'],
    ['Top', 'Bool', 'On'],
  ]);
  editorState.readings = { '/avatar/parameters/Hat': true, '/avatar/parameters/Top': true };
  await tick();
  expect(read()[0]).toEqual(['Cap', 'Bool', 'On']);
});

describe('typing', () => {
  it('keeps the focus and caret in the name, and names the row at once', async () => {
    render(Page);
    const name = screen.getByPlaceholderText<HTMLInputElement>('name');
    await user.click(name);
    name.setSelectionRange(1, 1);
    await user.keyboard('XY');
    expect(name).toHaveFocus();
    expect([name.value, name.selectionStart]).toEqual(['CXYap', 3]);
    expect(rows()[0]).toBe('CXYap');
    expect(screen.getByText('“robot, cxyap on”')).toBeInTheDocument();
    expect(button('Save')).toBeEnabled();
  });

  it('keeps other words as typed, also in the middle of the list', async () => {
    editorState.editing!.controls[0].also = ['hat', 'beanie'];
    render(Page);
    const words = screen.getByPlaceholderText<HTMLInputElement>('comma separated');
    expect(words).toHaveValue('hat, beanie');
    await user.click(words);
    words.setSelectionRange(3, 3);
    await user.keyboard(',lid,');
    expect(words).toHaveFocus();
    expect([words.value, words.selectionStart]).toEqual(['hat,lid,, beanie', 8]);
    expect(editorState.editing!.controls[0].also).toEqual(['hat', 'lid', '', ' beanie']);

    await user.click(screen.getByText('Top', { selector: '.item .name' }));
    expect(screen.getByPlaceholderText('comma separated')).toHaveValue('');
  });
});

describe('the lists', () => {
  it('shows a menu and its first toggle when you pick it', async () => {
    render(Page);
    expect(selected()).toBe('Cap');
    await user.click(button('Head1'));
    expect(rows()).toEqual(['Horns']);
    expect(selected()).toBe('Horns');
    await user.click(button('All toggles3'));
    expect(document.querySelectorAll('details.group')).toHaveLength(2);
  });

  it('selects with the keyboard', async () => {
    render(Page);
    document.querySelectorAll<HTMLElement>('.item')[1].focus();
    await user.keyboard('{Enter}');
    expect(selected()).toBe('Top');
  });

  it('moves on to the neighbour after a removal, and restores', async () => {
    render(Page);
    await user.click(button('Remove'));
    expect(window.confirm).not.toHaveBeenCalled();
    expect(rows()).toEqual(['Top']);
    expect(selected()).toBe('Top');
    await user.click(button('Remove'));
    expect(rows()).toEqual(['Horns']); // that menu is empty now
    await user.click(button('Removed2'));
    await user.click(within(pane('mid')).getAllByRole('button', { name: 'Restore' })[0]);
    expect(rows()).toEqual(['Top']);
    expect(button('Clothes1')).toBeInTheDocument();
  });

  it('removes a whole menu, asking first when a row is on all avatars', async () => {
    editorState.editing!.controls[1].shared = true;
    render(Page);
    vi.mocked(window.confirm).mockReturnValueOnce(false);
    await user.click(button('Remove all of Clothes'));
    expect(rows()).toEqual(['Cap', 'Top']);
    await user.click(button('Remove all of Clothes'));
    expect(button('Removed2')).toBeInTheDocument();
    expect(rows()).toEqual(['Horns']);
  });

  it('adds a control, and deletes it for good', async () => {
    render(Page);
    await user.click(button('+ Add control'));
    expect(rows()).toEqual(['(new control)']);
    expect(screen.getByRole('heading', { name: 'New control' })).toBeInTheDocument();
    expect(button('+ Add another')).toBeDisabled();
    await user.click(button('Remove'));
    expect(editorState.editing!.controls).toHaveLength(3);
    expect(screen.getByText('Nothing added yet.')).toBeInTheDocument();
    expect(screen.getByText('Pick a toggle to change it.')).toBeInTheDocument();
  });

  it('tells the save which shared control you deleted', async () => {
    editorState.editing = avatar(
      control('Tail', 'Wag', 'Added', { custom: true, shared: true, source: 'VF1_Tail' })
    );
    render(Page);
    await user.click(button('Remove'));
    await user.click(button('Save'));
    expect(api.save.mock.calls[0][3]).toMatchObject({ deleted: ['VF1_Tail'] });
  });
});

describe('renaming a menu', () => {
  it('waits until your changes are saved', async () => {
    render(Page);
    editorState.dirty = true;
    await user.type(screen.getByLabelText('Menu name'), 's{Enter}');
    expect(window.alert).toHaveBeenCalledWith('Save your changes first, then rename the menu.');
    expect(api.renameMenu).not.toHaveBeenCalled();
  });

  const outfit = () =>
    avatar(
      control('Hat', 'Cap', 'Outfit', { menu_was: 'Clothes' }),
      control('Top', 'Top', 'Outfit', { menu_was: 'Clothes' })
    );

  it('says why the program refused a name', async () => {
    api.renameMenu.mockResolvedValue({
      name: 'Clothes',
      warning: 'This avatar already has a menu called Head.',
      editor: $state.snapshot(editorState.editing),
    });
    render(Page);
    const name = screen.getByLabelText('Menu name');
    await user.clear(name);
    await user.type(name, 'Head{Enter}');
    expect(screen.getByText('This avatar already has a menu called Head.')).toBeInTheDocument();
    expect(screen.getByLabelText('Menu name')).toHaveValue('Clothes');
  });

  it('shows the renamed menu with the same toggle selected, and locks the page until then', async () => {
    let answer = (_: unknown) => {};
    api.renameMenu.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    render(Page);
    await user.click(screen.getByText('Top', { selector: '.item .name' }));
    const name = screen.getByLabelText('Menu name');
    await user.clear(name);
    await user.type(name, 'Outfit ');
    await user.click(button('Rename menu'));
    expect(api.renameMenu).toHaveBeenCalledWith('avtr_abc', 'Clothes', 'Outfit ');
    expect(editorState.saving).toBe(true); // which makes the page inert, see layout.test
    answer({ name: 'Outfit', warning: 'Careful', editor: outfit() });
    await vi.waitFor(() => expect(screen.getByLabelText('Menu name')).toHaveValue('Outfit'));
    expect(editorState.saving).toBe(false);
    expect(selected()).toBe('Top');
    expect(screen.getByText('Careful')).toBeInTheDocument();
  });

  it('unlocks the page when renaming fails, and says why', async () => {
    api.renameMenu.mockRejectedValue('The disk is full');
    render(Page);
    await user.type(screen.getByLabelText('Menu name'), 's{Enter}');
    expect(screen.getByText('The disk is full')).toBeInTheDocument();
    expect(editorState.saving).toBe(false);
    expect(rows()).toEqual(['Cap', 'Top']);
  });

  it('leaves another avatar alone that you opened meanwhile', async () => {
    let answer = (_: unknown) => {};
    api.renameMenu.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    render(Page);
    await user.type(screen.getByLabelText('Menu name'), 's{Enter}');
    editorState.editing = { ...avatar(control('Tail', 'Wag', 'Body')), id: 'avtr_b' };
    answer({ name: 'Clothess', warning: '', editor: outfit() });
    await tick();
    await tick();
    expect(rows()).toEqual(['Wag']);
  });
});

it('resets names, but not on an avatar you opened meanwhile', async () => {
  editorState.editing!.controls[0].name = 'Mine';
  api.defaults.mockResolvedValue([control('Hat', 'Hat', 'Clothes')]);
  render(Page);
  await user.click(button('Reset names'));
  // The edited rows, so that what you added and shared stays.
  const [id, sent] = api.defaults.mock.lastCall!;
  expect([id, sent.length, sent[0].name]).toEqual(['avtr_abc', 3, 'Mine']);
  expect(rows()).toEqual(['Hat']);
  expect(editorState.dirty).toBe(true);

  let answer = (_: Control[]) => {};
  api.defaults.mockReturnValue(new Promise((done) => (answer = done)));
  await user.click(button('Reset names'));
  expect(editorState.saving).toBe(true);
  editorState.editing = { ...avatar(control('Tail', 'Wag', 'Body')), id: 'avtr_b' };
  answer([control('Hat', 'Hat', 'Clothes')]);
  await tick();
  await tick();
  expect(rows()).toEqual(['Wag']);
  expect(editorState.saving).toBe(false);
});

it('turns voice off and shares a toggle', async () => {
  render(Page);
  const [voice, shared] = screen.getAllByRole('switch');
  await user.click(voice);
  await user.click(shared);
  expect(voice).toHaveAttribute('aria-checked', 'false');
  expect(screen.getByText('Voice is off for this one.')).toBeInTheDocument();
  expect(texts(document.querySelector('.item')!)).toEqual([
    'Cap',
    'All avatars',
    'voice off',
    'Bool',
    '–',
  ]);
});

it('tests a toggle with its extras, and says so only on that one', async () => {
  editorState.editing!.controls[0].extra = ['Tail'];
  render(Page);
  await user.click(button('Test'));
  expect(api.tryParam).toHaveBeenCalledWith('avtr_abc', 'Hat', ['Tail']);
  expect(button('Sent')).toBeInTheDocument();
  await user.click(screen.getByText('Top', { selector: '.item .name' }));
  expect(button('Test')).toBeInTheDocument();
});

describe('the picker', () => {
  const dialog = () => document.querySelector<HTMLDialogElement>('#picker');
  const flip = async (param: string) => {
    program.handlers.forEach((heard) => heard([`/avatar/parameters/${param}`]));
    await tick();
  };

  it('points a new control at what you double-click', async () => {
    render(Page);
    await user.click(button('+ Add control'));
    await user.click(button('Choose what it controls…'));
    expect(screen.getByLabelText('Search')).toHaveFocus();
    await user.dblClick(within(dialog()!).getByText('Tail'));
    expect(dialog()).toBeNull();
    expect(editorState.editing!.controls.at(-1)).toMatchObject({ param: 'Tail', type: 'Bool' });
    expect(document.querySelector('#target')).toHaveFocus();
    expect(document.querySelector('#target')).toHaveTextContent('Body › Tail · Bool');
  });

  it('adds what you flip in game to a toggle, and lets it go again', async () => {
    render(Page);
    await user.click(button('+ Add another'));
    expect(dialog()).toHaveClass('multi');
    expect(texts(dialog()!)).toContain(
      'Only Bool entries are listed, so they can all take the same value.'
    );
    await user.click(button('◉ Pick it in game'));
    await flip('Tail');
    await user.click(button('Add'));
    expect(dialog()).toBeNull();
    expect(editorState.editing!.controls[0].extra).toEqual(['Tail']);
    expect(document.querySelector('#addextra')).toHaveFocus();
    expect(api.pickStop).toHaveBeenCalledOnce();
    expect(program.handlers.size).toBe(0);
    await user.click(button('Remove Body › Tail'));
    expect(editorState.editing!.controls[0].extra).toEqual([]);
  });

  it('stops looking however you leave', async () => {
    const leave = {
      cancel: () => user.click(button('Cancel')),
      escape: async () => dialog()!.close(), // what the browser does on Escape
      search: () => user.type(screen.getByLabelText('Search'), 'x'),
      button: () => user.click(button('Stop looking')),
      page: async () => cleanup(),
    };
    for (const [how, act] of Object.entries(leave)) {
      cleanup();
      api.pickStop.mockClear();
      render(Page);
      await user.click(button('+ Add another'));
      await user.click(button('◉ Pick it in game'));
      expect(program.handlers.size, how).toBe(1);
      await act();
      await vi.waitFor(() => expect(api.pickStop, how).toHaveBeenCalledOnce());
      expect(program.handlers.size, how).toBe(0);
    }
  });
});
