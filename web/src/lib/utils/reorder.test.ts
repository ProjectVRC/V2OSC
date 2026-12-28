import { describe, expect, it } from 'vitest';
import { rearrange } from './reorder.js';

describe('rearrange', () => {
  it('moves only the shown rows, between the places they already had', () => {
    const all = ['a', 'x', 'b', 'y', 'c'];
    expect(rearrange(all, ['c', 'a', 'b'])).toBe(true);
    expect(all).toEqual(['c', 'x', 'a', 'y', 'b']);
  });

  it('says when nothing moved', () => {
    const all = ['a', 'b', 'c'];
    expect(rearrange(all, ['a', 'c'])).toBe(false);
    expect(all).toEqual(['a', 'b', 'c']);
  });
});
