import { appState } from '#lib/state/app-state.svelte.js';
import { libraryState } from '#lib/state/library-state.svelte.js';
import { openEditor } from '#lib/state/navigation.js';
import { picturesState } from '#lib/state/pictures-state.svelte.js';
import type { Backend, LibraryAvatar, Snapshot } from '#lib/types/index.js';
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';
import { allowedSorts, arrange, dated, SORTS } from './library.js';

vi.mock('#lib/state/navigation.js', () => ({ openEditor: vi.fn(async () => true) }));

const avatar = (id: string, name: string, more: Partial<LibraryAvatar> = {}): LibraryAvatar => ({
  id,
  name,
  voice: '',
  suggestion: name.toLowerCase(),
  saved: false,
  uploaded: '',
  updated: '',
  author: '',
  lastWorn: '',
  own: false,
  favorite: false,
  ...more,
});
const fox = avatar('avtr_1', 'Fox', {
  voice: 'foxy',
  uploaded: '2024-01-01T12:00:00Z',
  author: 'Zed',
});
const cat = avatar('avtr_2', 'Cat', {
  uploaded: '2025-01-01T12:00:00Z',
  lastWorn: '2025-06-01T12:00:00Z',
  own: true,
  author: 'Me',
  favorite: true,
});
const bat = avatar('avtr_3', 'Bat');

const show = (settings: object = {}, more: object = {}) => {
  appState.snapshot = {
    avatar: { id: 'avtr_2', name: 'Cat', loaded: true },
    notice: '',
    settings: { wake: 'computer', use_vrcx: true, use_vrcxd: true, sort: '', ...settings },
    ...more,
  } as unknown as Snapshot;
};
const cards = () => [...document.querySelectorAll<HTMLElement>('.av')];
const names = () => cards().map((card) => card.querySelector('b')!.textContent);
const card = (name: string) => cards()[names().indexOf(name)];

describe('Avatars', () => {
  const api = {
    wear: vi.fn(),
    setVoiceName: vi.fn(),
    setSetting: vi.fn(),
    state: vi.fn(),
    picture: vi.fn(),
  };
  let see: (element: Element, visible: boolean) => void;

  beforeEach(() => {
    for (const call of Object.values(api)) call.mockReset().mockResolvedValue('');
    api.state.mockImplementation(async () => appState.snapshot);
    appState.api = api as unknown as Backend;
    libraryState.avatars = [fox, cat, bat].map((a) => ({ ...a }));
    picturesState.clear();
    show();
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- nothing draws from it
    const watched = new Map<Element, IntersectionObserverCallback>();
    see = (target, isIntersecting) =>
      watched.get(target)?.(
        [{ target, isIntersecting } as IntersectionObserverEntry],
        {} as IntersectionObserver
      );
    vi.stubGlobal(
      'IntersectionObserver',
      class {
        #mine: Element[] = [];
        #callback: IntersectionObserverCallback;
        constructor(callback: IntersectionObserverCallback) {
          this.#callback = callback;
        }
        observe(element: Element) {
          this.#mine.push(element);
          watched.set(element, this.#callback);
        }
        disconnect() {
          this.#mine.forEach((element) => watched.delete(element));
        }
      }
    );
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it('lists every avatar with what is known about it', () => {
    show({}, { notice: 'Trouble' });
    render(Page);
    expect(names()).toEqual(['Fox', 'Cat', 'Bat']);
    expect(document.querySelector('#notice')).toHaveTextContent('Trouble');
    expect(within(card('Fox')).getByText('By Zed')).toBeInTheDocument();
    expect(within(card('Cat')).queryByText('By Me')).toBeNull();
    expect(within(card('Cat')).getByText(/^Worn .*2025$/)).toBeInTheDocument();
    expect([...card('Cat').querySelectorAll('.tag')].map((e) => e.textContent)).toEqual([
      'Yours',
      'Favorite',
    ]);
    expect(card('Bat').querySelector('input')).toHaveAttribute(
      'placeholder',
      'voice name, e.g. bat'
    );
  });

  it('marks the one you wear, also when that changes', async () => {
    render(Page);
    const button = (name: string) => card(name).querySelector('.wear')!;
    expect(card('Cat')).toHaveClass('cur');
    expect(button('Cat')).toHaveTextContent('Wearing now');
    expect(button('Cat')).toBeDisabled();
    expect(button('Fox')).toHaveClass('main');
    show({}, { avatar: { id: 'avtr_1', name: 'Fox', loaded: true } });
    await tick();
    expect(card('Cat')).not.toHaveClass('cur');
    expect(button('Cat')).toHaveTextContent('Wear');
    expect(button('Fox')).toBeDisabled();
  });

  it('says it asked, for three seconds', async () => {
    vi.useFakeTimers();
    render(Page);
    const button = card('Fox').querySelector('.wear')!;
    await fireEvent.click(button);
    expect(api.wear).toHaveBeenCalledWith('avtr_1');
    expect(button).toHaveTextContent('Asked…');
    await vi.advanceTimersByTimeAsync(2900);
    expect(button).toHaveTextContent('Asked…');
    await vi.advanceTimersByTimeAsync(200);
    expect(button).toHaveTextContent('Wear');
  });

  it('saves a voice name, and says why one cannot be used', async () => {
    api.setVoiceName.mockResolvedValue('Fox already uses that.');
    render(Page);
    const box = card('Bat').querySelector('input')!;
    await fireEvent.change(box, { target: { value: 'foxy' } });
    expect(api.setVoiceName).toHaveBeenCalledWith('avtr_3', 'foxy');
    expect(await within(card('Bat')).findByText('Fox already uses that.')).toHaveClass('warn');
    api.setVoiceName.mockResolvedValue('');
    await fireEvent.change(box, { target: { value: 'batty' } });
    await vi.waitFor(() => expect(card('Bat').querySelector('.warn')!.textContent).toBe(''));
    // The search knows the new name.
    await fireEvent.input(screen.getByPlaceholderText('Search avatars'), {
      target: { value: 'BATTY' },
    });
    expect(names()).toEqual(['Bat']);
    expect(card('Bat').querySelector('input')).toHaveValue('batty');
  });

  it('asks for a picture only once its card is seen', async () => {
    api.picture.mockResolvedValue('blob:x');
    render(Page);
    await tick();
    see(card('Fox'), false);
    await tick();
    expect(api.picture).not.toHaveBeenCalled();
    see(card('Bat'), true);
    await tick();
    expect(api.picture).toHaveBeenCalledExactlyOnceWith('avtr_3');
    await vi.waitFor(() => expect(card('Bat').firstElementChild).toHaveAttribute('src', 'blob:x'));
  });

  it('opens the editor', async () => {
    render(Page);
    await fireEvent.click(within(card('Fox')).getByText('Edit toggles'));
    expect(openEditor).toHaveBeenCalledWith('avtr_1', '/toggles');
  });

  it('sorts, and remembers how', async () => {
    render(Page);
    const sorter = screen.getByTitle<HTMLSelectElement>('Sort by');
    await fireEvent.change(sorter, { target: { value: 'new' } });
    expect(names()).toEqual(['Cat', 'Fox', 'Bat']);
    expect(api.setSetting).toHaveBeenCalledWith('sort', 'new');
    expect(within(card('Bat')).getByText('Uploaded unknown')).toBeInTheDocument();
  });

  it('falls back when the saved order needs a permission you took back', () => {
    show({ sort: 'author', use_vrcxd: false });
    render(Page);
    const sorter = screen.getByTitle<HTMLSelectElement>('Sort by');
    expect(sorter).toHaveValue('');
    expect([...sorter.options].map((o) => o.value)).toEqual(['', 'new', 'old', 'updated', 'name']);
  });

  it('takes a fresh list at once, but not while you are busy with a card', async () => {
    render(Page);
    libraryState.avatars = [cat, bat].map((a) => ({ ...a }));
    await tick();
    expect(names()).toEqual(['Cat', 'Bat']);

    const box = card('Bat').querySelector('input')!;
    box.focus();
    box.value = 'half a na';
    libraryState.avatars = [bat, cat, fox].map((a) => ({ ...a }));
    await tick();
    expect(names()).toEqual(['Cat', 'Bat']);
    expect(box).toHaveFocus();
    expect(box).toHaveValue('half a na');

    // The next look has it.
    await fireEvent.input(screen.getByPlaceholderText('Search avatars'), {
      target: { value: 'a' },
    });
    expect(names()).toEqual(['Bat', 'Cat']);
  });
});

describe('the orders of the Avatars page', () => {
  const list = [
    avatar('avtr_1', 'b', { uploaded: '2024', updated: '2026', author: 'Ann' }),
    // Midday: a date alone is midnight UTC, which west of London is still the year before.
    avatar('avtr_2', 'c', { lastWorn: '2025-06-01T12:00:00Z' }),
    avatar('avtr_3', 'a', { uploaded: '2025', updated: '2025', author: 'abe', lastWorn: '2026' }),
  ];
  it.each([
    ['', 'bca'],
    ['new', 'abc'],
    ['old', 'bac'],
    ['updated', 'bac'],
    ['worn', 'acb'],
    ['author', 'abc'],
    ['name', 'abc'],
  ])('%s', (id, expected) => {
    const order = SORTS.find((sort) => sort.id === id)!;
    expect(
      arrange(list, '', order)
        .map((a) => a.name)
        .join('')
    ).toBe(expected);
  });

  it('leaves the list itself alone', () => {
    const before = [...list];
    arrange(list, '', SORTS.at(-1)!);
    expect(list).toEqual(before);
  });

  it('finds by author too', () => {
    expect(arrange(list, 'ANN', SORTS[0]).map((a) => a.id)).toEqual(['avtr_1']);
  });

  it('needs VRCX for dates and VRCXD for people', () => {
    expect(allowedSorts({}).map((s) => s.id)).toEqual(['', 'name']);
    expect(allowedSorts({ use_vrcxd: true }).map((s) => s.id)).toEqual([
      '',
      'worn',
      'author',
      'name',
    ]);
  });

  it('says the date the order goes by', () => {
    const [, newest, , updated] = SORTS;
    expect(dated(list[1], newest)).toBe('Uploaded unknown');
    expect(dated(list[1], updated)).toBe('Updated unknown');
    expect(dated(list[0], SORTS[0])).toBe('');
    expect(dated(list[1], SORTS[0])).toMatch(/^Worn .*2025$/);
  });
});
