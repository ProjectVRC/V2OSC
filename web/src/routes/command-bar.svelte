<script lang="ts">
  import { appState } from '#lib/state/app-state.svelte.js';

  let phrase = $state('');

  const snapshot = $derived(appState.snapshot);
  const stt = $derived(appState.providers?.stt);

  async function send(event: SubmitEvent) {
    event.preventDefault();
    await appState.act(() => appState.api.submit(phrase));
  }
</script>

<form id="typed" onsubmit={send}>
  <button
    type="button"
    disabled={!snapshot}
    title={stt ? `Send up to 8 seconds to ${stt}` : 'Record up to 8 seconds for local Vosk'}
    onclick={() => appState.act(() => appState.api.record())}
  >
    {snapshot?.recording ? 'Stop' : 'Record'}
  </button>
  <input
    id="phrase"
    required
    aria-label="Command"
    placeholder="{snapshot?.settings.wake ?? 'Computer'}, hat on"
    bind:value={phrase}
  />
  <button disabled={!snapshot}>Send</button>
  <button
    type="button"
    disabled={!snapshot}
    onclick={() => appState.act(() => appState.api.undo())}
  >
    Undo
  </button>
  <output id="message">
    {appState.failed ? `Startup failed · ${appState.failed}` : snapshot?.message}
  </output>
</form>
{#if snapshot?.status.rival}
  <div id="rival" class="warn" role="alert">
    <span>{snapshot.status.rival}</span>
    <button
      type="button"
      title="Until you close V2OSC"
      onclick={() => appState.act(() => appState.api.listenAnyway())}
    >
      Listen anyway
    </button>
  </div>
{/if}
