import { CHANGES } from '#lib/constants/changes.js';
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import GuideDialog from './guide-dialog.svelte';

const scroll = vi.fn<(this: Element, options?: ScrollIntoViewOptions) => void>();
beforeEach(() => {
  scroll.mockReset();
  Element.prototype.scrollIntoView = scroll as typeof Element.prototype.scrollIntoView;
});
const text = (selector: string) =>
  document.querySelector(selector)?.textContent?.replace(/\s+/g, ' ').trim();

describe('GuideDialog', () => {
  it('uses your wake word in the examples', async () => {
    const { rerender } = render(GuideDialog, { wake: 'robot', onclose: vi.fn() });
    expect(text('#g-say .say')).toBe('“robot, glasses on”');
    expect(text('#g-say .part b.a')).toBe('robot');
    expect(text('#g-voice')).toContain('Currently robot. Pick something');
    await rerender({ wake: 'fox' });
    expect(text('#g-say .say')).toBe('“fox, glasses on”');
  });

  it('opens at the beginning, or at what is new', () => {
    const { unmount } = render(GuideDialog, { wake: 'robot', onclose: vi.fn() });
    expect(scroll).not.toHaveBeenCalled();
    unmount();
    render(GuideDialog, { wake: 'robot', section: 'new', onclose: vi.fn() });
    expect(scroll.mock.contexts).toEqual([document.querySelector('#g-new')]);
  });

  it('has a button for every section', async () => {
    render(GuideDialog, { wake: 'robot', onclose: vi.fn() });
    const buttons = [...document.querySelectorAll<HTMLButtonElement>('#guide nav button')];
    for (const button of buttons) await userEvent.click(button);
    const sections = [...document.querySelectorAll('#guide section')];
    expect(sections).toHaveLength(12);
    expect(scroll.mock.contexts).toEqual(sections);
    expect(scroll).toHaveBeenLastCalledWith({ behavior: 'smooth' });
    expect(sections.map((s) => s.querySelector('h2')?.textContent)).toEqual(
      buttons.map((b) => b.textContent)
    );
  });

  it('closes from its button and the area around it, not from inside', async () => {
    const onclose = vi.fn();
    render(GuideDialog, { wake: 'robot', onclose });
    await userEvent.click(document.querySelector('#g-start')!);
    expect(onclose).not.toHaveBeenCalled();
    await userEvent.click(document.querySelector('#guide')!);
    expect(onclose).toHaveBeenCalledTimes(1);
    document.querySelector<HTMLDialogElement>('#guide')!.showModal();
    await userEvent.click(screen.getByTitle('Close (Esc)'));
    expect(onclose).toHaveBeenCalledTimes(2);
  });

  it('lists every version', () => {
    render(GuideDialog, { wake: 'robot', onclose: vi.fn() });
    const headings = [...document.querySelectorAll('#g-new h3')].map((h) => h.textContent);
    expect(headings).toEqual(CHANGES.map((c) => c.version));
    expect(headings.at(-1)).toBe('2.0.0');
    expect(document.querySelectorAll('#g-new li')).toHaveLength(
      CHANGES.flatMap((c) => c.lines).length
    );
  });
});
