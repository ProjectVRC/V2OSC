import { expect, test, vi } from 'vitest';
import { keepToLimit } from './line-limit.js';

const box = (value: string, selectionStart: number) => ({
  value,
  selectionStart,
  setSelectionRange: vi.fn(),
});

test('nine lines fit', () => {
  const typed = box('1\n2\n3\n4\n5\n6\n7\n8\n9', 3);
  expect(keepToLimit(typed, '')).toBe(true);
  expect(typed.setSelectionRange).not.toHaveBeenCalled();
});

test('a tenth line is refused, with the caret where it was', () => {
  const before = '1\n2\n3\n4\n5\n6\n7\n8\n9';
  const typed = box('1\n\n2\n3\n4\n5\n6\n7\n8\n9', 2); // Enter after the 1
  expect(keepToLimit(typed, before)).toBe(false);
  expect(typed.value).toBe(before);
  expect(typed.setSelectionRange).toHaveBeenCalledWith(1, 1);
});
