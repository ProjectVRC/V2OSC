import { fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Slider from './Slider.svelte';

const answers: (() => void)[] = [];
const onchange = vi.fn((_: number) => new Promise<void>((resolve) => answers.push(resolve)));
const slider = () => screen.getByRole<HTMLInputElement>('slider');
const percent = () => document.querySelector('.muted')!.textContent;
const drag = (to: number) => fireEvent.input(slider(), { target: { value: String(to) } });
const settled = async () => {
  await new Promise((resolve) => setTimeout(resolve));
  await tick();
};

describe('Slider', () => {
  beforeEach(() => {
    onchange.mockClear();
    answers.length = 0;
  });

  it('follows what is reported, but not while you hold it', async () => {
    const { rerender } = render(Slider, { value: 20, onchange });
    await rerender({ value: 30 });
    expect(slider()).toHaveValue('30');
    await fireEvent.pointerDown(slider());
    await drag(60);
    await rerender({ value: 40 });
    expect([slider().value, percent()]).toEqual(['60', '60%']);
    // Letting go comes before the change event, which must still see 60.
    await fireEvent.pointerUp(slider());
    expect(slider()).toHaveValue('60');
    await fireEvent.change(slider());
    expect(onchange).toHaveBeenCalledExactlyOnceWith(60);
  });

  it('keeps yours until the change has arrived, then follows again', async () => {
    const { rerender } = render(Slider, { value: 20, onchange });
    await drag(60);
    await fireEvent.change(slider());
    await rerender({ value: 21 });
    await settled();
    expect(slider()).toHaveValue('60');
    await rerender({ value: 60 });
    answers[0]();
    await settled();
    await rerender({ value: 62 });
    expect(slider()).toHaveValue('62');
  });

  it('goes back to what is reported when nothing came of it', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    render(Slider, { value: 20, onchange });
    await drag(60);
    await fireEvent.change(slider());
    answers[0]();
    await settled();
    expect([slider().value, percent()]).toEqual(['20', '20%']);

    onchange.mockRejectedValueOnce('no');
    await drag(70);
    await fireEvent.change(slider());
    await settled();
    expect(slider()).toHaveValue('20');
    error.mockRestore();
  });

  it('never jumps back while you hold an arrow key, and sends the last one', async () => {
    const { rerender } = render(Slider, { value: 20, onchange });
    for (const value of [21, 22, 23]) {
      await drag(value);
      await fireEvent.change(slider());
    }
    expect(onchange.mock.calls).toEqual([[21]]);
    await rerender({ value: 21 });
    answers[0]();
    await settled();
    expect(slider()).toHaveValue('23');
    expect(onchange.mock.calls).toEqual([[21], [23]]);
    await rerender({ value: 23 });
    answers[1]();
    await settled();
    expect(slider()).toHaveValue('23');
  });

  it('stays in your hand when an earlier change arrives', async () => {
    const { rerender } = render(Slider, { value: 20, onchange });
    await drag(60);
    await fireEvent.change(slider());
    await fireEvent.pointerDown(slider());
    await drag(80);
    await rerender({ value: 60 });
    answers[0]();
    await settled();
    expect(slider()).toHaveValue('80');
  });

  it('follows again when you only touched it, or put it back', async () => {
    const { rerender } = render(Slider, { value: 20, onchange });
    await fireEvent.pointerDown(slider());
    await drag(60);
    await drag(20);
    await fireEvent.pointerCancel(slider());
    await settled();
    await rerender({ value: 50 });
    expect(slider()).toHaveValue('50');
    expect(onchange).not.toHaveBeenCalled();
  });
});
