import type { Control } from '#lib/types/index.js';
import { describe, expect, it } from 'vitest';
import {
  categoryEntries,
  inCategory,
  menuCategory,
  menuOf,
  neighbour,
  settle,
} from './categories.js';

const control = (param: string, menu: string, more: Partial<Control> = {}): Control => ({
  param,
  name: param,
  also: [],
  menu,
  ...more,
});

const hat = control('Hat', 'Clothes');
const top = control('Top', 'Clothes');
const gone = control('Gone', 'Clothes', { removed: true });
const horns = control('Horns', 'Head');
const mine = control('Mine', 'Added', { custom: true });
const all = [hat, horns, top, gone, mine];

describe('inCategory', () => {
  it('lists removed rows only under Removed, and yours only under Added', () => {
    expect(inCategory(all, 'all')).toEqual([hat, horns, top]);
    expect(inCategory(all, 'menu:Clothes')).toEqual([hat, top]);
    expect(inCategory(all, 'added')).toEqual([mine]);
    expect(inCategory(all, 'removed')).toEqual([gone]);
  });

  it('keeps an avatar menu called Added apart from yours', () => {
    const theirs = control('Theirs', 'Added');
    expect(inCategory([mine, theirs], 'menu:Added')).toEqual([theirs]);
  });
});

it('counts each menu in the order of the avatar', () => {
  const { avatar, yours } = categoryEntries(all);
  expect(avatar.map((e) => [e.text, e.count])).toEqual([
    ['All toggles', 3],
    ['Clothes', 2],
    ['Head', 1],
  ]);
  expect(yours.map((e) => [e.text, e.count])).toEqual([
    ['Added by you', 1],
    ['Removed', 1],
  ]);
});

it('takes a menu name out of its category', () => {
  expect(menuOf(menuCategory('all'))).toBe('all');
  expect(menuOf('all')).toBeNull();
});

describe('settle', () => {
  it('begins with the first toggle of the first menu', () => {
    expect(settle(all, '', null)).toEqual({ category: 'menu:Clothes', selected: hat });
  });

  it('keeps what is chosen while it is still there', () => {
    expect(settle(all, 'menu:Clothes', top)).toEqual({ category: 'menu:Clothes', selected: top });
    expect(settle(all, 'menu:Clothes', gone).selected).toBe(hat);
  });

  it('leaves a menu that became empty', () => {
    const left = [hat, { ...horns, removed: true }];
    expect(settle(left, 'menu:Head', null)).toEqual({ category: 'menu:Clothes', selected: hat });
  });

  it('shows yours when the avatar has nothing', () => {
    expect(settle([], '', hat)).toEqual({ category: 'added', selected: null });
  });
});

it('selects the next row after a removal, or the one before the last', () => {
  expect(neighbour([hat, horns, top], horns)).toBe(top);
  expect(neighbour([hat, horns, top], top)).toBe(horns);
  expect(neighbour([hat], hat)).toBeNull();
});
