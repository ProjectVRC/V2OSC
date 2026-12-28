import { appState } from '#lib/state/app-state.svelte.js';
import type { Backend, Control, Parameter, ParameterType, Snapshot } from '#lib/types/index.js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { PickerState } from './picker-state.svelte.js';
import { offer } from './picker.js';

const program = vi.hoisted(() => ({
  handlers: new Set<(addresses: string[] | null) => void>(),
  calls: [] as string[],
}));
vi.mock('#lib/api/index.js', () => ({
  backend: {},
  on: async (_event: string, handler: (addresses: string[] | null) => void) => {
    program.handlers.add(handler);
    return () => program.handlers.delete(handler);
  },
}));
const flip = (...params: string[]) =>
  program.handlers.forEach((heard) => heard(params.map((p) => `/avatar/parameters/${p}`)));

const parameter = (param: string, type: ParameterType = 'Bool'): Parameter => ({
  param,
  key: param,
  index: 0,
  type,
  address: `/avatar/parameters/${param}`,
  label: param === 'Tail' ? 'Body › Tail' : `Clothes › ${param}`,
});
const params = [
  parameter('Hat'),
  parameter('Top'),
  parameter('Tail'),
  parameter('Shoes'),
  parameter('Hue', 'Float'),
];
const control = (param: string, more: Partial<Control> = {}): Control => ({
  param,
  name: param,
  also: [],
  menu: '',
  type: 'Bool',
  ...more,
});
function open(adding = false, mine = control(adding ? 'Hat' : '', { custom: true })) {
  const controls = adding ? [mine] : [control('Hat', { name: 'Cap' }), mine];
  const editor = { id: 'avtr_abc', name: 'Demo', params, controls, presets: [] };
  return new PickerState('avtr_abc', offer(editor, mine, adding));
}
const names = (list: Parameter[]) => list.map((p) => p.param);
const settled = () => new Promise((done) => setTimeout(done));

let pickStart: ReturnType<typeof vi.fn<Backend['pickStart']>>;

beforeEach(() => {
  program.handlers.clear();
  program.calls.length = 0;
  pickStart = vi.fn(async () => {
    program.calls.push('start');
    return '';
  });
  appState.api = {
    pickStart: (id: string, known: string[]) => pickStart(id, known),
    pickStop: async () => void program.calls.push('stop'),
  } as unknown as Backend;
  appState.snapshot = { status: { game: true } } as Snapshot;
});

describe('browsing', () => {
  it('shows a folder, then every match of a search', () => {
    const picker = open();
    expect(names(picker.list)).toEqual(['Tail']);
    picker.openFolder('Clothes');
    expect(names(picker.list)).toEqual(['Top', 'Shoes', 'Hue']);
    expect(picker.folders).toEqual([
      { name: 'Body', count: 1, open: false },
      { name: 'Clothes', count: 3, open: true },
    ]);
    picker.search('t');
    picker.search('to');
    expect(names(picker.list)).toEqual(['Top']);
    expect(picker.folders).toEqual([{ name: 'Clothes', count: 1, open: false }]);
  });

  it('takes the only match on Enter', () => {
    const picker = open();
    expect(picker.takeOnlyMatch()).toBe(false);
    picker.search('clothes');
    expect(picker.takeOnlyMatch()).toBe(false);
    picker.search('shoes');
    expect(picker.takeOnlyMatch()).toBe(true);
    expect(names(picker.picked)).toEqual(['Shoes']);
  });

  it('picks one, or several to add', () => {
    const one = open();
    one.choose(params[1]);
    one.choose(params[2]);
    expect(names(one.picked)).toEqual(['Tail']);
    const several = open(true);
    several.choose(params[1]);
    several.choose(params[2]);
    several.choose(params[1]);
    expect(names(several.picked)).toEqual(['Tail']);
  });
});

describe('picking in game', () => {
  it('picks what you flip', async () => {
    const picker = open();
    await picker.toggleLooking();
    expect(pickStart).toHaveBeenCalledWith(
      'avtr_abc',
      params.map((p) => p.address)
    );
    expect(picker.note).toBe('Waiting… now flip the toggle in your VRChat menu.');
    flip('Top');
    expect(names(picker.picked)).toEqual(['Top']);
    expect(picker.note).toBe('Got it: Clothes › Top');
    flip('Tail', 'Top');
    expect(names(picker.list)).toEqual(['Tail', 'Top']);
    expect(picker.picked).toEqual([]);
    expect(picker.note).toBe('2 things changed. Click the one you meant.');
  });

  it('keeps the list under you once you chose, and stops', async () => {
    const picker = open();
    await picker.toggleLooking();
    flip('Tail', 'Top');
    picker.choose(params[1]);
    await settled();
    expect(names(picker.list)).toEqual(['Tail', 'Top']);
    expect([picker.looking, picker.note]).toEqual([false, '']);
    expect(program.calls).toEqual(['start', 'stop']);
    expect(program.handlers.size).toBe(0);
  });

  it('ticks what you flip, but not again after you untick it', async () => {
    const picker = open(true);
    await picker.toggleLooking();
    flip('Top');
    flip('Tail', 'Top');
    expect(names(picker.picked)).toEqual(['Top', 'Tail']);
    expect(picker.note).toContain('Ticked what you flipped (2).');
    picker.picked = [params[1]];
    flip('Shoes', 'Tail', 'Top');
    expect(names(picker.picked)).toEqual(['Top', 'Shoes']);
  });

  it('says why a flipped one is not on offer', async () => {
    const picker = open();
    await picker.toggleLooking();
    flip('Hat', 'Unknown');
    expect(picker.note).toContain('already in your toggles as “Cap”');
    expect(names(picker.list)).toEqual(['Tail']);
  });

  it('uses a flip reported before the start was answered', async () => {
    pickStart = vi.fn(async () => {
      flip('Top');
      return '';
    });
    const picker = open();
    await picker.toggleLooking();
    expect(names(picker.picked)).toEqual(['Top']);
  });

  it('stops when the avatar changed', async () => {
    const picker = open();
    await picker.toggleLooking();
    program.handlers.forEach((heard) => heard(null));
    await settled();
    expect(picker.looking).toBe(false);
    expect(picker.note).toBe('The avatar changed or reloaded. Press “Pick it in game” again.');
    expect(program.calls).toEqual(['start', 'stop']);
    expect(program.handlers.size).toBe(0);
  });

  it('shows why it could not start', async () => {
    pickStart = vi.fn(async () => 'Wear this avatar first.');
    const picker = open();
    await picker.toggleLooking();
    await settled();
    expect([picker.looking, picker.note]).toEqual([false, 'Wear this avatar first.']);
    expect(program.handlers.size).toBe(0);

    pickStart = vi.fn(() => Promise.reject('No such avatar'));
    await picker.toggleLooking();
    expect(picker.note).toBe('No such avatar');
  });

  it('says when VRChat is not connected', async () => {
    appState.snapshot = { status: { game: false } } as Snapshot;
    const picker = open();
    await picker.toggleLooking();
    expect(picker.note).toContain("(VRChat doesn't seem to be connected.)");
  });

  it('stops after its start when closed while starting', async () => {
    let answer = (_: string) => {};
    pickStart = vi.fn(() => {
      program.calls.push('start');
      return new Promise<string>((done) => (answer = done));
    });
    const picker = open();
    const starting = picker.toggleLooking();
    await settled();
    picker.stop();
    await settled();
    expect(program.calls).toEqual(['start']);
    answer('');
    await starting;
    await settled();
    expect(program.calls).toEqual(['start', 'stop']);
    expect(picker.looking).toBe(false);
    expect(program.handlers.size).toBe(0);
  });

  it('never ends the next one with the stop of the one before', async () => {
    const picker = open();
    await picker.toggleLooking();
    picker.stop();
    await picker.toggleLooking();
    await settled();
    expect(program.calls).toEqual(['start', 'stop', 'start']);
    expect(picker.looking).toBe(true);
    expect(program.handlers.size).toBe(1);
  });
});
