import { editorState } from '#lib/state/editor-state.svelte.js';
import type { Control } from '#lib/types/index.js';
import { render } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import Reading from './Reading.svelte';

const control = (more: Partial<Control>) =>
  ({ param: 'X', address: '/x', name: 'x', type: 'Bool', also: [], menu: '', ...more }) as Control;

describe('Reading', () => {
  afterEach(() => {
    editorState.readings = null;
  });

  it.each([
    [{}, true, 'On'],
    [{}, false, 'Off'],
    [{ inverted: true }, false, 'On'],
    [{ type: 'Float' }, 0.456, '46%'],
    [{ type: 'Int' }, 3, '3'],
    [{}, null, '–'],
    [{ address: '/other' }, true, '–'],
  ] as const)('%o at %s reads %s', (more, value, text) => {
    editorState.readings = { '/x': value };
    render(Reading, { control: control(more) });
    expect(document.querySelector('.reading b')).toHaveTextContent(text);
    expect(document.querySelector('.reading')).toHaveAttribute('title', 'Current value');
  });

  it('says how to see a value, and leaves the type out while nothing is chosen', () => {
    render(Reading, { control: control({ param: '' }) });
    expect(document.querySelector('.reading')).toHaveTextContent(/^–$/);
    expect(document.querySelector('.reading')).toHaveAttribute(
      'title',
      'Wear this avatar to see its value'
    );
  });
});
