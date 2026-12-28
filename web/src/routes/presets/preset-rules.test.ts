import type { Control, Preset } from '#lib/types/index.js';
import { expect, it, describe as suite } from 'vitest';
import {
  boxText,
  boxValue,
  copyPreset,
  countSteps,
  describe,
  describeElsewhere,
  displayName,
  extrasByParam,
  presetFromValues,
  setStep,
  usableControls,
} from './preset-rules.js';

const control = (name: string, type: Control['type'], more: Partial<Control> = {}): Control => ({
  param: name,
  name,
  type,
  also: [],
  menu: 'Clothes',
  ...more,
});
const hat = control('Hat', 'Bool');
const coat = control('Coat', 'Bool');
const glow = control('Glow', 'Float');
const style = control('Style', 'Int');
const all = [hat, coat, glow, style];
const preset = (more: Partial<Preset> = {}): Preset => ({ name: '', also: [], steps: [], ...more });

suite('describing a preset', () => {
  it('says what turns on, turns off and is set, in the order of the controls', () => {
    const p = preset({
      steps: [
        { param: 'Style', value: 3, int: true },
        { param: 'Glow', value: 0.256 },
        { param: 'Coat', value: false },
        { param: 'Hat', value: true },
      ],
    });
    expect(describe(p, all)).toBe('Turns on: Hat  ·  Turns off: Coat  ·  Sets: Glow 26%, Style 3');
  });

  it('says when there is nothing, here or at all', () => {
    const elsewhere = [{ param: 'Wings', value: true }];
    expect(describe(preset(), all)).toBe('Nothing chosen yet.');
    expect(describe(preset({ elsewhere }), all)).toBe('Nothing chosen yet.');
    expect(describe(preset({ elsewhere, global: true }), all)).toBe('Nothing on this avatar.');
  });

  it('names steps for other avatars by their name or the end of the parameter', () => {
    expect(describeElsewhere({ param: 'VF3_a/Wings', value: true })).toBe('Wings on');
    expect(describeElsewhere({ param: 'x', name: 'Tail', value: false })).toBe('Tail off');
    expect(describeElsewhere({ param: 'x', name: 'Tail', value: 2, int: true })).toBe('Tail 2');
    expect(describeElsewhere({ param: 'x', name: 'Tail', value: 0.5 })).toBe('Tail 50%');
  });

  it('shows a preset without a phrase as unnamed', () => {
    expect(displayName(preset({ name: '  ' }))).toBe('(unnamed)');
    expect(displayName(preset({ name: ' beach ' }))).toBe('beach');
  });
});

suite('steps', () => {
  it('sets, replaces and clears one, and marks whole numbers', () => {
    const p = preset();
    setStep(p, hat, true);
    setStep(p, style, 4);
    setStep(p, hat, false);
    expect(p.steps).toEqual([
      { param: 'Style', value: 4, int: true },
      { param: 'Hat', value: false },
    ]);
    expect(countSteps(p, all)).toBe(2);
    setStep(p, style, null);
    expect(p.steps).toEqual([{ param: 'Hat', value: false }]);
  });

  it('keeps typed numbers within the limits, and blank means no change', () => {
    expect(boxValue(glow, '')).toBeNull();
    expect(boxValue(glow, '0')).toBe(0);
    expect(boxValue(glow, '35')).toBe(0.35);
    expect(boxValue(glow, '300')).toBe(1);
    expect(boxValue(style, '300')).toBe(255);
    expect(boxValue(style, '-4')).toBe(0);
  });

  it('shows zero as a number and nothing as blank', () => {
    const p = preset({ steps: [{ param: 'Glow', value: 0 }] });
    expect(boxText(p, glow)).toBe('0');
    expect(boxText(p, style)).toBe('');
    setStep(p, glow, 0.29);
    expect(boxText(p, glow)).toBe('29');
  });
});

suite('making presets', () => {
  it('copies under a free name, without the other phrases', () => {
    const original = preset({
      name: ' Beach ',
      also: ['sea'],
      steps: [{ param: 'Hat', value: true }],
      global: true,
      elsewhere: [{ param: 'Wings', value: true }],
      shown: { a: 1 },
    });
    const copy = copyPreset(original, [original, preset({ name: 'beach COPY ' })]);
    expect(copy).toEqual({ ...original, name: 'Beach copy 2', also: [] });
    copy.steps[0].value = false;
    expect(original.steps[0].value).toBe(true);
  });

  it('leaves the copy of an unnamed preset unnamed', () => {
    expect(copyPreset(preset(), [preset()]).name).toBe('');
  });

  it('takes what you are wearing, without what VRChat has not reported', () => {
    const values = { Hat: 1, Glow: 0.4, Style: '7', Other: true };
    expect(presetFromValues(all, values)).toEqual({
      name: '',
      also: [],
      steps: [
        { param: 'Hat', value: true },
        { param: 'Glow', value: 0.4 },
        { param: 'Style', value: 7, int: true },
      ],
    });
  });

  it('uses only controls that are there, named and pointed at something', () => {
    const removed = control('Old', 'Bool', { removed: true });
    const unnamed = control('X', 'Bool', { name: '' });
    const added = control('', 'Bool', { name: 'New' });
    expect(usableControls([hat, removed, unnamed, added])).toEqual([hat]);
  });

  it('lists the extras of every control', () => {
    expect(extrasByParam([hat, control('Coat', 'Bool', { extra: ['Hood'] })])).toEqual({
      Hat: [],
      Coat: ['Hood'],
    });
  });
});
