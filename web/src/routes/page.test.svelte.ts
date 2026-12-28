import { appState } from '#lib/state/app-state.svelte.js';
import { openEditor } from '#lib/state/navigation.js';
import { picturesState } from '#lib/state/pictures-state.svelte.js';
import type { Backend, Snapshot } from '#lib/types/index.js';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';
import { few, keyed, matching, type LiveControl } from './now-wearing.js';

vi.mock('#lib/state/navigation.js', () => ({ openEditor: vi.fn(async () => true) }));

const control = (param: string, more: Partial<LiveControl> = {}): LiveControl => ({
  param,
  name: param,
  also: [],
  menu: 'Clothes',
  type: 'Bool',
  value: false,
  ...more,
});
const base = {
  avatar: { id: 'avtr_abc', name: 'Fox', loaded: true },
  controls: [control('Hat')],
  presets: [],
  settings: { wake: 'computer' },
  heard: '',
  notice: '',
  clashes: [],
  status: { warn: [] },
} as unknown as Snapshot;
const show = (more: object = {}) => {
  appState.snapshot = { ...base, ...more };
};

describe('Now wearing', () => {
  const api = { press: vi.fn(), applyPreset: vi.fn(), state: vi.fn(), picture: vi.fn() };
  beforeEach(() => {
    for (const call of Object.values(api)) call.mockReset().mockResolvedValue(null);
    api.state.mockImplementation(async () => appState.snapshot);
    appState.api = api as unknown as Backend;
    picturesState.clear();
    show();
  });
  afterEach(async () => {
    // The search is kept between visits.
    const search = document.querySelector<HTMLInputElement>('#search');
    if (search) await fireEvent.input(search, { target: { value: '' } });
  });

  it('says what to do without an avatar', () => {
    show({ avatar: null });
    render(Page);
    expect(screen.getByRole('heading')).toHaveTextContent('No avatar yet');
    expect(
      screen.getByText('Start VRChat with OSC on, then switch avatars once.')
    ).toBeInTheDocument();
  });

  it('has the avatar, its picture and what to say on top', async () => {
    api.picture.mockResolvedValue('blob:fox');
    render(Page);
    expect(screen.getByRole('heading')).toHaveTextContent('Fox');
    expect(screen.getByText('1 controls · say “computer, …”')).toBeInTheDocument();
    expect(document.querySelector('.heard')).toHaveTextContent(
      'Try: “computer, …” then a name and “on” or “off”'
    );
    await vi.waitFor(() =>
      expect(document.querySelector('.thumb')).toHaveAttribute('src', 'blob:fox')
    );
    show({ heard: 'hat on' });
    await tick();
    expect(document.querySelector('.heard')).toHaveTextContent('Heard: “hat on”');
  });

  it('warns about what needs your attention', () => {
    show({
      notice: 'Trouble',
      status: { warn: ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'] },
      clashes: ['dress'],
    });
    render(Page);
    expect(
      [...document.querySelectorAll('.warn')].map((e) => e.textContent.trim().replace(/\s+/g, ' '))
    ).toEqual([
      'Trouble',
      "The recognizer doesn't know: a, b, c, d, e, f and 2 more. Rename those if you want to say them.",
      'Shared names, so say the menu first (e.g. “top dress”): dress',
    ]);
  });

  it('explains an avatar without a file, and one without names', async () => {
    show({ avatar: { ...base.avatar, loaded: false }, controls: [] });
    render(Page);
    expect(screen.getByText(/hasn't written a file for this avatar yet/)).toBeInTheDocument();
    expect(screen.queryByText('Add controls')).toBeNull();
    show({ controls: [] });
    await tick();
    await fireEvent.click(screen.getByText('Add controls'));
    expect(openEditor).toHaveBeenCalledWith('avtr_abc', '/toggles');
  });

  it('switches what you press, and shows what is not known', async () => {
    show({ controls: [control('Hat', { value: null }), control('Coat', { value: true })] });
    render(Page);
    const hat = document.getElementById('row:Hat')!;
    const coat = document.getElementById('row:Coat')!;
    expect(hat).toHaveClass('unknown');
    expect(coat).toHaveClass('on');
    await fireEvent.click(hat);
    expect(api.press).toHaveBeenLastCalledWith('avtr_abc', 'Hat', true);
    await fireEvent.click(coat);
    expect(api.press).toHaveBeenLastCalledWith('avtr_abc', 'Coat', false);
    expect(api.state).toHaveBeenCalledTimes(2);
  });

  it('runs a preset, also with two of the same name', async () => {
    const steps = [{ param: 'Hat', value: true }];
    show({
      presets: [
        { name: 'beach', also: [], steps: [] },
        { name: 'beach', also: [], steps },
      ],
    });
    render(Page);
    const chips = screen.getAllByText('★ beach');
    expect(chips[1]).toHaveAttribute('title', 'Say “computer, beach”');
    await fireEvent.click(chips[1]);
    expect(api.applyPreset).toHaveBeenCalledWith('avtr_abc', 'beach', steps, null);
  });

  it('finds toggles by name and menu, and keeps the search for your next visit', async () => {
    show({ controls: [control('Hat'), control('Tail', { menu: 'Body' })] });
    const { unmount } = render(Page);
    await fireEvent.input(document.querySelector('#search')!, { target: { value: ' BODY ' } });
    expect(document.getElementById('row:Hat')).toBeNull();
    expect(document.getElementById('row:Tail')).toBeInTheDocument();
    unmount();
    render(Page);
    expect(document.querySelector('#search')).toHaveValue(' BODY ');
    expect(document.getElementById('row:Hat')).toBeNull();
    await fireEvent.input(document.querySelector('#search')!, { target: { value: 'zzz' } });
    expect(screen.getByText('No toggle matches that.')).toBeInTheDocument();
  });

  it('presses the percentage of a slider, and shows what came of it', async () => {
    const slider = (value: number) =>
      show({ controls: [control('Tone', { type: 'Float', value })] });
    slider(0.2);
    api.press.mockImplementation(async () => slider(0.6));
    render(Page);
    const input = document.getElementById('slide:Tone')!;
    expect(input).toHaveAccessibleName('Tone');
    await fireEvent.input(input, { target: { value: '60' } });
    await fireEvent.change(input);
    expect(api.press).toHaveBeenCalledExactlyOnceWith('avtr_abc', 'Tone', 0.6);
    await vi.waitFor(() => expect(api.state).toHaveBeenCalled());
    expect(input).toHaveValue('60');

    // The program says beside the command box why it couldn't, and answers all the same.
    api.press.mockResolvedValue(undefined);
    await fireEvent.input(input, { target: { value: '90' } });
    await fireEvent.change(input);
    await vi.waitFor(() => expect(input).toHaveValue('60'));
  });
});

describe('the lists on Now wearing', () => {
  it('shortens a long list', () => {
    expect(few(['a', 'b'])).toBe('a, b');
    expect(few(['1', '2', '3', '4', '5', '6', '7'])).toBe('1, 2, 3, 4, 5, 6 and 1 more');
  });

  it('gives two controls of the same thing their own keys', () => {
    const list = keyed([control('Hat'), control('Hat', { name: 'cap' }), control('Coat')]);
    expect(new Set(list.map(({ key }) => key)).size).toBe(3);
  });

  it('shows everything without a search', () => {
    const list = [control('Hat')];
    expect(matching(list, '  ')).toEqual(list);
  });
});
