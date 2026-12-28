import type { Control, EditorData, Parameter, ParameterType } from '#lib/types/index.js';
import { describe, expect, it } from 'vitest';
import { example, extrasOf, pointAt, removeQuestion, targetText, wordsText } from './controls.js';

const control = (param: string, more: Partial<Control> = {}): Control => ({
  param,
  name: param,
  also: [],
  menu: 'Clothes',
  ...more,
});
const parameter = (param: string, type: ParameterType = 'Bool'): Parameter => ({
  param,
  key: param,
  index: 0,
  type,
  address: `/avatar/parameters/${param}`,
  label: `Clothes › ${param}`,
});

it('says how to change each type', () => {
  expect(example(control('Hat', { type: 'Bool' }), 'robot')).toBe('“robot, hat on”');
  expect(example(control('Hue', { type: 'Float' }), 'robot')).toBe('“robot, hue fifty percent”');
  expect(example(control('Style', { type: 'Int' }), 'robot')).toBe('“robot, style three”');
  expect(example(control('', { name: '' }), 'robot')).toBe('“robot, name on”');
  expect(example(control('Hat', { use: false }), 'robot')).toBe('Voice is off for this one.');
});

describe('wordsText', () => {
  it('leaves what you are typing alone', () => {
    for (const typed of ['cap,', 'cap,beanie', 'cap ,  beanie', ',', '']) {
      expect(wordsText(typed, typed.split(','))).toBe(typed);
    }
  });

  it('writes out words that came from somewhere else', () => {
    expect(wordsText('', ['cap', 'beanie'])).toBe('cap, beanie');
    expect(wordsText('cap ,', ['cap'])).toBe('cap');
    expect(wordsText('cap', [])).toBe('');
  });
});

it('says what a control changes', () => {
  expect(targetText([parameter('Hat')], 'Hat', true)).toBe('Clothes › Hat  ·  Bool');
  expect(targetText([parameter('Hat')], 'Hat', false)).toBe('Clothes › Hat');
  expect(targetText([], 'Hat', true)).toBe('Choose what it controls…');
});

describe('pointAt', () => {
  const params = [parameter('Hat'), parameter('Top'), parameter('Hue', 'Float')];

  it('changes nothing when it is the same one', () => {
    const c = control('Hat', { custom: true, source: 'old', extra: ['Top'] });
    expect(pointAt(c, params[0], params)).toBe(false);
    expect(c.source).toBe('old');
  });

  it('drops extras that could not take the same value', () => {
    const c = control('Hat', { type: 'Bool', source: 'old', extra: ['Top', 'Hue', 'Elsewhere'] });
    expect(pointAt(c, params[2], params)).toBe(true);
    expect(c).toMatchObject({ param: 'Hue', type: 'Float', address: params[2].address, extra: [] });
    expect(c).not.toHaveProperty('source');
  });

  it('keeps extras of the same type, except the new target itself', () => {
    const c = control('Hat', { type: 'Bool', extra: ['Top', 'Elsewhere'] });
    pointAt(c, params[1], params);
    expect(c.extra).toEqual(['Elsewhere']);
  });
});

it('names extras by your toggles, their label, or what was saved', () => {
  const hat = control('Hat', {
    extra: ['VF1_Top', 'Shoes', 'Folder/Tail', 'Shoes'],
    more: [{ saved: 'VF1_Top', param: 'VF2_Top' }],
  });
  const current: EditorData = {
    id: 'avtr_abc',
    name: 'Demo',
    params: [parameter('Hat'), parameter('VF2_Top'), parameter('Shoes')],
    controls: [hat, control('VF2_Top', { name: 'Shirt' }), control('Shoes', { removed: true })],
    presets: [],
  };
  expect(extrasOf(current, hat).map((e) => [e.saved, e.text, e.parameter?.param])).toEqual([
    ['VF1_Top', 'Shirt', 'VF2_Top'],
    ['Shoes', 'Clothes › Shoes', 'Shoes'],
    ['Folder/Tail', 'Tail', undefined],
  ]);
});

it('asks before a removal that reaches further than this row', () => {
  expect(removeQuestion(control('Hat'))).toBe('');
  expect(removeQuestion(control('', { name: '', custom: true }))).toBe('');
  expect(removeQuestion(control('Hat', { custom: true }))).toBe(
    'Delete "Hat"? Controls you added can\'t be restored.'
  );
  expect(removeQuestion(control('Hat', { name: '', custom: true }))).toContain('"this control"');
  expect(removeQuestion(control('Hat', { shared: true }))).toBe(
    '"Hat" is set for all avatars. Remove it from all of them? It happens when you press Save.'
  );
  expect(removeQuestion(control('Hat', { shared: true, custom: true }))).toBe(
    'Delete "Hat" from all avatars? It happens when you press Save.'
  );
});
