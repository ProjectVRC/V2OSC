import type { Control, EditorData, Parameter, ParameterType } from '#lib/types/index.js';
import { describe, expect, it } from 'vitest';
import { offer, wordsOf } from './picker.js';

const parameter = (param: string, label: string, type: ParameterType = 'Bool'): Parameter => ({
  param,
  key: param,
  index: 0,
  type,
  address: `/avatar/parameters/${param}`,
  label,
});
const control = (param: string, more: Partial<Control> = {}): Control => ({
  param,
  name: param,
  also: [],
  menu: 'Clothes',
  type: 'Bool',
  ...more,
});

const params = [
  parameter('Loose', 'Loose'),
  parameter('Hat', 'Clothes › Hat'),
  parameter('Top', 'Clothes › Top'),
  parameter('Hue', 'Clothes › Hue', 'Float'),
  parameter('Tail', 'Body › Back › Tail'),
];
const editor = (...controls: Control[]): EditorData => ({
  id: 'avtr_abc',
  name: 'Demo',
  params,
  controls,
  presets: [],
});
const names = (list: Parameter[]) => list.map((p) => p.param);

describe('choosing what it controls', () => {
  const mine = control('Top', { custom: true });
  const current = editor(
    control('Hat', { name: 'Cap' }),
    control('Loose', { removed: true }),
    mine
  );

  it('offers what no other toggle has, beginning at the current one', () => {
    const o = offer(current, mine, false);
    expect(names(o.free)).toEqual(['Top', 'Hue', 'Tail']);
    expect(o.folder).toBe('Clothes');
    expect(names(o.picked)).toEqual(['Top']);
  });

  it('begins in the first folder when nothing is chosen, with Other last', () => {
    const fresh = control('', { custom: true });
    const o = offer(editor(fresh), fresh, false);
    expect(o.folders).toEqual(['Body › Back', 'Clothes', 'Other']);
    expect(o.folder).toBe('Body › Back');
  });

  it('says which toggle already has it', () => {
    const o = offer(current, mine, false);
    expect(o.why(params[1])).toBe(
      'That one is already in your toggles as “Cap”. Flip a different one.'
    );
    expect(o.why(params[0])).toBe(
      'That one is already in your toggles as “Loose”, under Removed. Flip a different one.'
    );
  });
});

describe('adding to a toggle', () => {
  const hat = control('Hat', { extra: ['VF1_Top'], more: [{ saved: 'VF1_Top', param: 'Top' }] });
  const current = editor(hat, control('Tail', { name: 'Wag' }));

  it('offers others of its type, also those your other toggles have', () => {
    expect(names(offer(current, hat, true).free)).toEqual(['Loose', 'Tail']);
  });

  it('begins beside the toggle, or else among your other toggles', () => {
    expect(offer(current, hat, true).folder).toBe('Body › Back');
    const alone = control('Hat');
    expect(offer(editor(alone), alone, true).folder).toBe('Clothes');
  });

  it('uses the names you gave your toggles, also to search', () => {
    const o = offer(current, hat, true);
    expect(o.nameOf(params[4], true)).toBe('Wag');
    expect(o.nameOf(params[1], false)).toBe('Hat');
    expect(o.matches(params[4], wordsOf(' WAG  back '))).toBe(true);
    expect(o.matches(params[4], wordsOf('wag hat'))).toBe(false);
  });

  it('says why something is not on offer', () => {
    const o = offer(current, hat, true);
    expect(o.why(params[2])).toBe(
      '“Clothes › Top” is already on this toggle. Flip a different one.'
    );
    expect(o.why(params[3])).toBe(
      "“Clothes › Hue” is a Float and this toggle is a Bool, so they can't share a value. A preset can do both."
    );
  });
});

it('offers nothing when everything is taken', () => {
  const fresh = control('', { custom: true });
  const o = offer(editor(fresh, ...params.map((p) => control(p.param))), fresh, false);
  expect(o.free).toEqual([]);
  expect(o.folder).toBe('');
});
