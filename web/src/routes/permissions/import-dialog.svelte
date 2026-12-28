<script lang="ts">
  import Modal from '#lib/components/Modal.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { MergeMode, SetupSummary } from '#lib/types/index.js';
  import { messageOf } from '#lib/utils/error.js';
  import { canImport, coverage, leftOut, outcome, partsOf } from './setup-texts.js';

  /** `summary` is of the file you chose. The program keeps the file itself. */
  let { summary, onclose }: { summary: SetupSummary; onclose: () => void } = $props();

  let mode = $state<MergeMode>('keep');
  let importing = $state(false);
  let problem = $state('');
  let done = $state.raw<{ lines: string[] } | null>(null);

  async function run() {
    const used = mode;
    importing = true;
    try {
      const reply = await appState.api.applySetup(used);
      const lines = [outcome(reply.summary, used), ...leftOut(reply.summary)];
      if (reply.paused) lines.push('Listening is paused. Press Resume to go on.');
      if (reply.backup) {
        lines.push(`Your old profile is saved as ${reply.backup} in %LOCALAPPDATA%\\V2OSC-Rust.`);
      }
      done = { lines };
    } catch (error) {
      problem = `Couldn't import: ${messageOf(error)}. Nothing was changed.`;
    } finally {
      importing = false;
    }
  }

  function closed() {
    onclose();
    // Every page still shows the old setup, so start afresh.
    if (done) location.reload();
  }

  const stay = (event: Event) => {
    if (importing) event.preventDefault();
  };
</script>

<!-- WebView2 lets a second Escape close a dialog without asking, unless the key itself is stopped. -->
<svelte:window onkeydown={(e) => e.key === 'Escape' && stay(e)} />

<Modal id="import-setup" onclose={closed} oncancel={stay}>
  {#snippet children(close)}
    {#if done}
      <h1>Imported</h1>
      {#each done.lines as line (line)}<p>{line}</p>{/each}
      <div class="pickfoot">
        <button type="button" class="main" onclick={close}>Close</button>
      </div>
    {:else}
      <h1>Import presets and names</h1>
      <p>{coverage(summary)}</p>
      {#each partsOf(summary) as { key, name, text } (key)}
        <div class="set"><span>{name}</span><span class="muted">{text}</span></div>
      {/each}
      {#each leftOut(summary) as line (line)}<p>{line}</p>{/each}
      {#if summary.conflicts}
        <div class="set">
          <span>Where they differ</span>
          <select aria-label="Where they differ" bind:value={mode}>
            <option value="keep">Keep mine</option>
            <option value="replace">Replace matching</option>
          </select>
        </div>
      {/if}
      <p>
        Your profile is backed up first.{editorState.dirty
          ? ' Your unsaved edits will be lost.'
          : ''}
      </p>
      <div class="warn">{problem}</div>
      <div class="pickfoot">
        <button type="button" disabled={importing} onclick={close}>Cancel</button>
        <button
          type="button"
          class="main"
          disabled={importing || !canImport(summary, mode)}
          onclick={run}
        >
          Import
        </button>
      </div>
    {/if}
  {/snippet}
</Modal>
