<script lang="ts">
  import PageHeader from '#lib/components/PageHeader.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';

  const log = $derived(appState.current.log);

  const clear = () => appState.act(() => appState.api.clearLog());
</script>

<PageHeader title="Activity" subtitle="What the app heard and did, newest first.">
  {#snippet actions()}
    <button id="clear" type="button" disabled={!log.length} onclick={clear}>Clear</button>
  {/snippet}
</PageHeader>
{#if log.length}
  <div class="card narrow">
    {#each log as { time, said, result }, i (i)}
      <div class="set">
        <span>{time} {said && `“${said}”`}</span><span class="muted">{result}</span>
      </div>
    {/each}
  </div>
{:else}
  <p class="muted">Nothing yet.</p>
{/if}
