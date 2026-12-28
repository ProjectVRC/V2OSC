import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { backend, on } from './index.js';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => 'answer') }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));

describe('backend', () => {
  beforeEach(() => void vi.mocked(invoke).mockClear());

  it('calls the command of the same name in snake case, with named arguments', async () => {
    expect(await backend.setVoiceName('avtr_abc', 'fox')).toBe('answer');
    expect(invoke).toHaveBeenLastCalledWith('set_voice_name', { id: 'avtr_abc', text: 'fox' });

    await backend.state();
    expect(invoke).toHaveBeenLastCalledWith('state', {});

    await backend.applyPreset('avtr_abc', 'beach', [], null);
    expect(invoke).toHaveBeenLastCalledWith('apply_preset', {
      id: 'avtr_abc',
      name: 'beach',
      steps: [],
      extras: null,
    });

    await backend.save('avtr_abc', [], [], { dragged: true });
    expect(invoke).toHaveBeenLastCalledWith('save', {
      id: 'avtr_abc',
      controls: [],
      presets: [],
      actions: { dragged: true },
    });
  });

  it('gives every method a command of its own that Rust can be named after', async () => {
    const methods = Object.values(backend) as (() => Promise<unknown>)[];
    for (const method of methods) await method();
    const commands = vi.mocked(invoke).mock.calls.map(([command]) => command);
    expect(new Set(commands).size).toBe(methods.length);
    for (const command of commands) expect(command).toMatch(/^[a-z]+(_[a-z]+)*$/);
  });

  it('hands on what an event carries', async () => {
    const heard = vi.fn();
    await on('picked', heard);
    const [name, handler] = vi.mocked(listen).mock.lastCall!;
    expect(name).toBe('picked');
    handler({ event: 'picked', id: 1, payload: ['/avatar/parameters/Hat'] });
    expect(heard).toHaveBeenCalledWith(['/avatar/parameters/Hat']);
  });
});
