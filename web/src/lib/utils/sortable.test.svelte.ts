import SortableRows from '#lib/testing/SortableRows.svelte';
import { fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const row = (name: string) => document.querySelector<HTMLElement>(`[data-name="${name}"]`)!;
const order = () =>
  [...document.querySelectorAll<HTMLElement>('.item')].map((e) => e.dataset.name).join('');
const middle = (name: string) =>
  [...document.querySelectorAll('.item')].indexOf(row(name)) * 20 + 10;

const down = (target: Element, y: number, button = 0) =>
  fireEvent.pointerDown(target, { pointerId: 1, button, buttons: 1, clientY: y });
const move = (y: number, init: PointerEventInit = {}) =>
  fireEvent.pointerMove(window, { pointerId: 1, buttons: 1, clientY: y, ...init });
const up = () => fireEvent.pointerUp(window, { pointerId: 1 });

describe('sortable', () => {
  const onsort = vi.fn();
  const onpick = vi.fn();
  beforeEach(() => {
    onsort.mockReset();
    onpick.mockReset();
    // jsdom has no layout, so each row is 20 high where it stands.
    vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (
      this: Element
    ) {
      if (this.classList.contains('pane')) return new DOMRect(0, 0, 100, 1000);
      return new DOMRect(0, [...this.parentElement!.children].indexOf(this) * 20, 100, 20);
    });
  });
  afterEach(async () => {
    vi.restoreAllMocks();
    vi.useRealTimers();
    await new Promise((resolve) => setTimeout(resolve)); // the swallowed click is over
  });
  const show = (props = {}) =>
    render(SortableRows, { names: ['a', 'b', 'c', 'd'], onsort, onpick, ...props });

  it('moves the row while you drag, and leaves the page to Svelte when you let go', async () => {
    const { rerender } = show();
    await down(row('a'), middle('a'));
    await move(55);
    expect(order()).toBe('bcad');
    expect(row('a')).toHaveClass('moving');
    expect(document.body).toHaveClass('sorting');
    await up();
    expect(onsort).toHaveBeenCalledExactlyOnceWith(['b', 'c', 'a', 'd']);
    expect(order()).toBe('abcd');
    expect(row('a')).not.toHaveClass('moving');
    expect(document.body).not.toHaveClass('sorting');
    await rerender({ names: ['b', 'c', 'a', 'd'] });
    expect(order()).toBe('bcad');
    expect(document.querySelector('.pane')!.lastElementChild).toHaveTextContent('after the rows');
  });

  it('goes to the end and to the front', async () => {
    show();
    await down(row('b'), middle('b'));
    await move(500);
    expect(order()).toBe('acdb');
    expect(document.querySelector('.pane')!.lastElementChild).toHaveTextContent('after the rows');
    await move(-50);
    expect(order()).toBe('bacd');
    await up();
    expect(onsort).toHaveBeenCalledWith(['b', 'a', 'c', 'd']);
  });

  it('is an ordinary click until you have moved it a little', async () => {
    show();
    await down(row('a'), 10);
    await move(15);
    await up();
    await fireEvent.click(row('a'));
    expect(onsort).not.toHaveBeenCalled();
    expect(onpick).toHaveBeenCalledWith('a');
  });

  it('swallows the click that letting go causes, and only that one', async () => {
    show();
    await down(row('a'), 10);
    await move(35);
    window.dispatchEvent(new PointerEvent('pointerup', { pointerId: 1 }));
    row('b').click();
    expect(onpick).not.toHaveBeenCalled();
    await new Promise((resolve) => setTimeout(resolve));
    row('b').click();
    expect(onpick).toHaveBeenCalledWith('b');
  });

  it.each([
    ['the pointer is cancelled', () => fireEvent.pointerCancel(window, { pointerId: 1 })],
    ['the window loses focus', () => fireEvent.blur(window)],
    ['the button was released unnoticed', () => move(60, { buttons: 0 })],
  ])('puts the row back when %s', async (_, cancel) => {
    show();
    await down(row('a'), 10);
    await move(55);
    expect(order()).toBe('bcad');
    await cancel();
    expect(order()).toBe('abcd');
    expect(onsort).not.toHaveBeenCalled();
    expect(document.body).not.toHaveClass('sorting');
    await move(75);
    expect(order()).toBe('abcd');
  });

  it('ignores buttons inside a row, other mouse buttons and other pointers', async () => {
    show();
    await down(row('a').querySelector('button')!, 10);
    await move(55);
    expect(order()).toBe('abcd');
    await up();
    await down(row('a'), 10, 2);
    await move(55);
    expect(order()).toBe('abcd');
    await down(row('a'), 10);
    await move(55, { pointerId: 2 });
    expect(order()).toBe('abcd');
    await up();
  });

  it('leaves out rows that stay where they are', async () => {
    show({ fixed: ['c'] });
    expect(row('c')).not.toHaveClass('sortable');
    await down(row('c'), middle('c'));
    await move(5);
    expect(order()).toBe('abcd');
    await up();
    await down(row('a'), middle('a'));
    await move(500);
    await up();
    expect(onsort).toHaveBeenCalledWith(['b', 'd', 'a']);
  });

  it('still sorts a row whose classes changed because you selected it', async () => {
    show();
    await fireEvent.click(row('b'));
    await tick();
    expect(row('b')).toHaveClass('sel', 'sortable');
    await down(row('a'), 10);
    await move(35);
    await up();
    expect(onsort).toHaveBeenCalledWith(['b', 'a', 'c', 'd']);
  });

  it('scrolls the list while you hold near its edge', async () => {
    vi.useFakeTimers();
    show();
    const pane = document.querySelector('.pane')!;
    await down(row('a'), 500);
    await move(990);
    vi.advanceTimersByTime(30);
    expect(pane.scrollTop).toBe(9);
    await up();
    vi.advanceTimersByTime(300);
    expect(pane.scrollTop).toBe(9);
  });

  it('stops when the rows go away in the middle of it', async () => {
    const { unmount } = show();
    await down(row('a'), 10);
    await move(55);
    unmount();
    expect(document.body).not.toHaveClass('sorting');
    await up();
    expect(onsort).not.toHaveBeenCalled();
  });
});
