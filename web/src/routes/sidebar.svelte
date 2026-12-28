<script lang="ts">
  import { PAGES } from '#lib/constants/pages.js';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { openPage } from '#lib/state/navigation.js';
  import { logged } from '#lib/utils/error.js';

  let { path }: { path: string } = $props();

  const settings = $derived(appState.snapshot?.settings);
  const status = $derived(appState.snapshot?.status);
  const ready = $derived(status?.mic === 'ok');

  const connection = $derived(
    appState.failed
      ? 'Unable to start'
      : !status
        ? 'Starting…'
        : status.game
          ? 'VRChat connected'
          : 'VRChat not found'
  );
  const listening = $derived.by(() => {
    if (!settings || !status) return '';
    const mic = !settings.listening
      ? 'Paused'
      : ready
        ? `Listening for “${settings.wake}”`
        : status.mic;
    return mic + (status.port ? ` · ${status.port}` : '');
  });
</script>

<aside>
  <div class="logo"><img src="/icon.svg" alt="" width="24" height="24" /><span>V2OSC</span></div>
  <nav id="nav">
    {#each PAGES as item (item.path)}
      <button
        type="button"
        title={item.name}
        class={{ on: item.path === path }}
        aria-current={item.path === path ? 'page' : undefined}
        onclick={() => logged(openPage(item.path))}
      >
        <!-- eslint-disable-next-line svelte/no-at-html-tags -- fixed drawings from constants/pages.ts -->
        <svg viewBox="0 0 24 24">{@html item.icon}</svg><span>{item.name}</span>
      </button>
    {/each}
  </nav>
  <div class="state">
    <div>
      <span class={['dot', { ok: status?.game && ready }]}></span><span>{connection}</span>
    </div>
    <div class="muted">{listening}</div>
    <button
      type="button"
      disabled={!settings}
      onclick={() => appState.setSetting('listening', !settings?.listening)}
    >
      {settings && !settings.listening ? 'Resume' : 'Pause'}
    </button>
  </div>
</aside>
