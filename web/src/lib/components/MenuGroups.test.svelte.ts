import { fireEvent, render, screen } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import MenuGroups from './MenuGroups.svelte';

interface Row {
  name: string;
  menu: string;
  main?: boolean;
}
const rows = (menu: string, count: number, main = false): Row[] =>
  Array.from({ length: count }, (_, i) => ({ name: `${menu} ${i}`, menu, main }));

const children = createRawSnippet<[Row[], string]>((list) => ({
  render: () => `<p>${list().length} rows</p>`,
}));
const menus = () => [...document.querySelectorAll('details')];
const open = () => menus().map((menu) => menu.open);

// What was opened is kept while the program runs, so each test uses its own scope.
describe('MenuGroups', () => {
  it('makes a card of each menu, in the order they come', () => {
    render(MenuGroups<Row>, {
      scope: 'cards',
      controls: [...rows('Hats', 2), ...rows('Coats', 1), ...rows('Hats', 1)],
      children,
      columns: true,
    });
    expect(menus().map((m) => m.querySelector('summary')!.textContent)).toEqual([
      'Hats3',
      'Coats1',
    ]);
    expect(open()).toEqual([true, true]);
    expect(document.querySelector('.columns')!.children).toHaveLength(2);
  });

  it('starts a long list closed, except the main menu and what openIf names', () => {
    render(MenuGroups<Row>, {
      scope: 'long',
      controls: [...rows('A', 29), ...rows('B', 1, true), ...rows('C', 1)],
      children,
      openIf: (list) => list[0].menu === 'C',
    });
    expect(open()).toEqual([false, true, true]);
  });

  it('collapses and expands everything, and remembers it per scope', async () => {
    const props = { scope: 'fold', controls: [...rows('A', 1), ...rows('B', 1)], children };
    const { unmount } = render(MenuGroups<Row>, props);
    await fireEvent.click(screen.getByText('Collapse all'));
    expect(open()).toEqual([false, false]);
    menus()[1].open = true;
    await vi.waitFor(() => expect(open()).toEqual([false, true]));
    await new Promise((resolve) => setTimeout(resolve));
    unmount();
    const again = render(MenuGroups<Row>, props);
    expect(open()).toEqual([false, true]);
    again.unmount();
    render(MenuGroups<Row>, { ...props, scope: 'fold elsewhere' });
    expect(open()).toEqual([true, true]);
    await fireEvent.click(screen.getByText('Collapse all'));
    await fireEvent.click(screen.getByText('Expand all'));
    expect(open()).toEqual([true, true]);
  });

  it('keeps a menu open when the reason it opened goes away', async () => {
    const props = { scope: 'sticky', controls: [...rows('A', 30), ...rows('B', 1)], children };
    const { rerender } = render(MenuGroups<Row>, { ...props, openIf: (l) => l[0].menu === 'B' });
    expect(open()).toEqual([false, true]);
    await new Promise((resolve) => setTimeout(resolve));
    await rerender({ openIf: () => false });
    expect(open()).toEqual([false, true]);
  });

  it('opens every search result, and forgets what you closed in it', async () => {
    const props = { scope: 'list', controls: [...rows('A', 40), ...rows('B', 1)], children };
    const { rerender } = render(MenuGroups<Row>, props);
    expect(open()).toEqual([false, false]);
    await rerender({ scope: 'search:x', remember: false });
    expect(open()).toEqual([true, true]);
    await fireEvent.click(screen.getByText('Collapse all'));
    expect(open()).toEqual([false, false]);
    await rerender({ scope: 'search:xy' });
    expect(open()).toEqual([true, true]);
    await rerender({ scope: 'list', remember: true });
    expect(open()).toEqual([false, false]);
  });
});
