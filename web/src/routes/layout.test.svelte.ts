import { appState } from '#lib/state/app-state.svelte.js';
import { editorState } from '#lib/state/editor-state.svelte.js';
import type { Backend, EditorData, SaveReply, Snapshot } from '#lib/types/index.js';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { createRawSnippet, tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Layout from './+layout.svelte';

const handlers = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());
const at = vi.hoisted(() => ({ go: (_path: string) => {} }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    handlers.set(name, handler);
    return () => handlers.delete(name);
  }),
}));
vi.mock('$app/state', async () => {
  const { SvelteURL } = await import('svelte/reactivity');
  const url = new SvelteURL('http://localhost/');
  at.go = (path) => (url.pathname = path);
  return { page: { url } };
});
vi.mock('$app/navigation', () => ({ goto: vi.fn(async (path: string) => at.go(path)) }));

const snapshot = (more: object = {}) =>
  ({
    release: '0.4.0',
    message: 'Ready',
    recording: false,
    avatar: { id: 'avtr_worn', name: 'Fox', loaded: true },
    settings: { wake: 'computer', listening: true, widths: { nav: 222 }, skip_welcome: true },
    status: { game: true, mic: 'ok', port: '', rival: '', warn: [] },
    ...more,
  }) as unknown as Snapshot;
const data = (id: string): EditorData => ({ id, name: id, params: [], controls: [], presets: [] });
const children = createRawSnippet(() => ({ render: () => '<p>the page</p>' }));
const main = () => document.querySelector<HTMLElement>('#page')!;
const nav = (name: string) => screen.getByTitle(name);

describe('the window', () => {
  const api = {
    providers: vi.fn(),
    state: vi.fn(),
    editor: vi.fn(),
    avatars: vi.fn(),
    save: vi.fn(),
    watchReadings: vi.fn(),
    setSetting: vi.fn(),
    submit: vi.fn(),
    record: vi.fn(),
    undo: vi.fn(),
    listenAnyway: vi.fn(),
  };
  const start = async () => {
    render(Layout, { children });
    await vi.waitFor(() => expect(main()).toHaveTextContent('the page'));
  };

  beforeEach(() => {
    for (const call of Object.values(api)) call.mockReset().mockResolvedValue(undefined);
    api.providers.mockResolvedValue({ stt: '', tts: '' });
    api.state.mockImplementation(async () => snapshot());
    api.editor.mockImplementation(async (id: string) => data(id));
    api.avatars.mockResolvedValue([]);
    appState.api = api as unknown as Backend;
    appState.snapshot = null;
    appState.failed = '';
    editorState.editing = null;
    editorState.dirty = false;
    at.go('/');
  });

  it('shows nothing until it knows the state, then the page and what is going on', async () => {
    render(Layout, { children });
    expect(screen.getByText('Starting…')).toBeInTheDocument();
    expect(main()).toBeEmptyDOMElement();
    await vi.waitFor(() => expect(main()).toHaveTextContent('the page'));
    expect(screen.getByText('VRChat connected')).toBeInTheDocument();
    expect(screen.getByText('Listening for “computer”')).toBeInTheDocument();
    expect(document.querySelector('.dot')).toHaveClass('ok');
    await vi.waitFor(() =>
      expect(document.querySelector<HTMLElement>('#app')!.style.getPropertyValue('--w-nav')).toBe(
        '222px'
      )
    );
    expect(document.querySelector('#message')).toHaveTextContent('Ready');
    expect(document.querySelector('#version')).toHaveTextContent('v0.4.0');
    expect(document.documentElement.dataset.theme).toBe('midnight');
  });

  it('says why it could not start', async () => {
    vi.spyOn(console, 'error').mockImplementationOnce(() => {});
    api.providers.mockRejectedValue('No profile');
    render(Layout, { children });
    expect(await screen.findByText('Unable to start')).toBeInTheDocument();
    expect(document.querySelector('#message')).toHaveTextContent('Startup failed · No profile');
  });

  it('starts on the first page after a reload', async () => {
    at.go('/permissions');
    await start();
    await vi.waitFor(() => expect(nav('Now wearing')).toHaveAttribute('aria-current', 'page'));
  });

  it('puts you at the top of a new page, with focus still on the sidebar', async () => {
    await start();
    main().scrollTop = 300;
    appState.snapshot = snapshot({ message: 'Something else' });
    await tick();
    expect(main().scrollTop).toBe(300);
    nav('Audio').focus();
    await fireEvent.click(nav('Audio'));
    await vi.waitFor(() => expect(nav('Audio')).toHaveClass('on'));
    expect(main().scrollTop).toBe(0);
    expect(nav('Audio')).toHaveFocus();
  });

  it('locks the page while an avatar loads, and unlocks it when you go elsewhere', async () => {
    await start();
    api.editor.mockReturnValue(new Promise(() => {}));
    await fireEvent.click(nav('Edit toggles'));
    await vi.waitFor(() => expect(main().inert).toBe(true));
    await fireEvent.click(nav('Audio'));
    await vi.waitFor(() => expect(main().inert).toBe(false));
    expect(nav('Audio')).toHaveClass('on');
  });

  it('locks only the editors during a save', async () => {
    await start();
    await fireEvent.click(nav('Presets'));
    await vi.waitFor(() => expect(main()).toHaveClass('fill'));
    let answer = (_: SaveReply) => {};
    api.save.mockReturnValue(new Promise<SaveReply>((resolve) => (answer = resolve)));
    editorState.changed();
    const saving = editorState.save();
    await tick();
    expect(main().inert).toBe(true);
    await fireEvent.click(nav('Audio'));
    await vi.waitFor(() => expect(main().inert).toBe(false));
    expect(main()).not.toHaveClass('fill');
    await fireEvent.click(nav('Presets'));
    await vi.waitFor(() => expect(main().inert).toBe(true));
    answer({ ok: true, warning: '', editor: null });
    await saving;
    await vi.waitFor(() => expect(main().inert).toBe(false));
  });

  it('follows the values of the avatar on Edit toggles, and only there', async () => {
    await start();
    await fireEvent.click(nav('Edit toggles'));
    await vi.waitFor(() => expect(api.watchReadings).toHaveBeenCalledWith('avtr_worn'));
    handlers.get('readings')!({ payload: { '/hat': true } });
    expect(editorState.readings).toEqual({ '/hat': true });
    await fireEvent.click(nav('Presets'));
    await vi.waitFor(() => expect(api.watchReadings).toHaveBeenLastCalledWith(null));
    expect(editorState.readings).toBeNull();
    expect(handlers.has('readings')).toBe(false);
  });

  it('does not start following when you left before it could listen', async () => {
    const { listen } = await import('@tauri-apps/api/event');
    await start();
    let ready = () => {};
    const stop = vi.fn();
    vi.mocked(listen).mockReturnValueOnce(new Promise((resolve) => (ready = () => resolve(stop))));
    await fireEvent.click(nav('Edit toggles'));
    await vi.waitFor(() => expect(nav('Edit toggles')).toHaveClass('on'));
    await fireEvent.click(nav('Audio'));
    await vi.waitFor(() => expect(nav('Audio')).toHaveClass('on'));
    ready();
    await vi.waitFor(() => expect(stop).toHaveBeenCalledOnce());
    expect(api.watchReadings).not.toHaveBeenCalledWith('avtr_worn');
  });

  it('stops following only after it has started', async () => {
    let started = () => {};
    api.watchReadings.mockImplementationOnce(() => new Promise<void>((done) => (started = done)));
    await start();
    await fireEvent.click(nav('Edit toggles'));
    await vi.waitFor(() => expect(api.watchReadings).toHaveBeenCalledWith('avtr_worn'));
    await fireEvent.click(nav('Audio'));
    await vi.waitFor(() => expect(nav('Audio')).toHaveClass('on'));
    expect(api.watchReadings).toHaveBeenCalledOnce();
    started();
    await vi.waitFor(() => expect(api.watchReadings).toHaveBeenLastCalledWith(null));
  });

  it('sends what you type, and keeps it for another go', async () => {
    await start();
    const box = screen.getByLabelText('Command');
    expect(box).toHaveAttribute('placeholder', 'computer, hat on');
    await fireEvent.input(box, { target: { value: 'computer, hat on' } });
    await fireEvent.submit(document.querySelector('#typed')!);
    expect(api.submit).toHaveBeenCalledWith('computer, hat on');
    expect(box).toHaveValue('computer, hat on');
  });

  it('warns about another program that listens, until you say it may', async () => {
    api.state.mockResolvedValueOnce(
      snapshot({ status: { ...snapshot().status, rival: 'Another one listens.' } })
    );
    await start();
    expect(screen.getByRole('alert')).toHaveTextContent('Another one listens.');
    await fireEvent.click(screen.getByText('Listen anyway'));
    expect(api.listenAnyway).toHaveBeenCalledOnce();
    await vi.waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
  });

  it('pauses and resumes', async () => {
    await start();
    api.state.mockResolvedValue(
      snapshot({ settings: { ...snapshot().settings, listening: false } })
    );
    await fireEvent.click(screen.getByText('Pause'));
    expect(api.setSetting).toHaveBeenCalledWith('listening', false);
    expect(await screen.findByText('Resume')).toBeInTheDocument();
    expect(screen.getByText('Paused')).toBeInTheDocument();
  });

  it('takes focus off a number box when the wheel passes over it', async () => {
    await start();
    const box = document.createElement('input');
    box.type = 'number';
    document.body.append(box);
    box.focus();
    await fireEvent.wheel(box);
    expect(box).not.toHaveFocus();
    box.remove();
  });
});
