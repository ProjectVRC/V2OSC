<script lang="ts">
  import { page } from '$app/state';
  import { on } from '#lib/api/index.js';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { columnsState } from '#lib/state/columns-state.svelte.js';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import { isEditor, openPage } from '#lib/state/navigation.js';
  import { logged } from '#lib/utils/error.js';
  import ResizeHandle from '#lib/components/ResizeHandle.svelte';
  import { onMount } from 'svelte';
  import '../app.css';
  import CommandBar from './command-bar.svelte';
  import GuideDialog from './guide-dialog.svelte';
  import Sidebar from './sidebar.svelte';
  import WelcomeDialog from './welcome-dialog.svelte';

  let { children } = $props();

  let guide = $state<'closed' | 'start' | 'new'>('closed');
  let welcome = $state(false);

  const path = $derived(page.url.pathname);
  const settings = $derived(appState.snapshot?.settings);

  onMount(() => {
    // A reload, as after an import, starts on the first page again.
    if (path !== '/') void logged(openPage('/'));
    const starting = appState.start().then((stop) => {
      columnsState.load(appState.settings.widths);
      welcome = !appState.settings.skip_welcome;
      return stop;
    });
    starting.catch(console.error); // the command bar shows it
    return () => void starting.then((stop) => stop()).catch(() => {});
  });

  // What the avatar being edited is set to in VRChat, while its values are on the page.
  const watched = $derived(path === '/toggles' ? (editorState.editing?.id ?? null) : null);
  $effect(() => {
    const id = watched;
    if (!id) return;
    let left = false;
    const listening = on('readings', (values) => {
      if (!left) editorState.readings = values;
    });
    void logged(listening.then(() => (left ? undefined : watch(id))));
    return () => {
      left = true;
      void watch(null);
      void logged(listening.then((stop) => stop()));
      editorState.readings = null;
    };
  });
  // In order, so the last one is what stays.
  let watching: Promise<unknown> = Promise.resolve();
  const watch = (id: string | null) =>
    (watching = watching.then(() => logged(appState.api.watchReadings(id))));

  // A new page starts at the top.
  let main: HTMLElement;
  $effect(() => {
    void path;
    main.scrollTop = 0;
  });

  $effect(() => {
    document.documentElement.dataset.theme = settings?.theme || 'midnight';
    document.documentElement.dataset.size = settings?.size ?? '';
  });
</script>

<svelte:document
  onwheel={(e) => {
    // A focused number box would otherwise change when the wheel passes over it.
    const box = e.target as HTMLInputElement;
    if (box.type === 'number') box.blur();
  }}
/>

<div id="app" style={columnsState.style}>
  <Sidebar {path} />
  <ResizeHandle name="nav" />
  <div class="view">
    <CommandBar />
    <main
      bind:this={main}
      id="page"
      class={{ fill: isEditor(path) && editorState.editing }}
      inert={editorState.loading || (editorState.saving && isEditor(path))}
    >
      {#if appState.snapshot}
        {#key path}{@render children()}{/key}
      {/if}
    </main>
    <footer>
      <span>
        <button id="version" type="button" title="What's new" onclick={() => (guide = 'new')}>
          {appState.snapshot ? `v${appState.snapshot.release}` : ''}
        </button> · Rust edition
      </span>
      <button id="help" type="button" title="How to use V2OSC" onclick={() => (guide = 'start')}>
        ?
      </button>
    </footer>
  </div>
</div>

{#if guide !== 'closed'}
  <GuideDialog
    wake={settings?.wake ?? 'computer'}
    section={guide === 'new' ? 'new' : undefined}
    onclose={() => (guide = 'closed')}
  />
{/if}
{#if welcome && appState.snapshot}
  <WelcomeDialog onclose={() => (welcome = false)} />
{/if}
