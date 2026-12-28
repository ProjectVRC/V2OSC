<script lang="ts">
  import { appState } from '#lib/state/app-state.svelte.js';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { SetupSummary } from '#lib/types/index.js';
  import { messageOf } from '#lib/utils/error.js';
  import ImportDialog from './import-dialog.svelte';
  import { exportChoices } from './setup-texts.js';

  // Presets, names and voice names as a file. docs/portable-format.md says what is in it.
  let note = $state('');
  let picked = $state.raw<{ id: string; name: string } | null>(null);
  let found = $state.raw<SetupSummary | null>(null);

  const worn = $derived(appState.current.avatar);
  const choices = $derived(exportChoices(worn?.loaded ? worn : null, editorState.editing, picked));

  async function show(work: () => Promise<void>) {
    try {
      await work();
    } catch (error) {
      note = messageOf(error);
    }
  }
  const save = () =>
    show(async () => {
      const text = await appState.api.exportSetup(picked?.id ?? '');
      note = text && editorState.dirty ? `${text}. Your unsaved edits aren't in it.` : text;
    });
  const read = () =>
    show(async () => {
      const summary = await appState.api.readSetup();
      note = '';
      found = summary;
    });
</script>

<div class="card narrow">
  <b>Presets and names</b>
  <p class="muted">
    Share or back up your presets, toggle names and avatar voice names. Your settings and messages
    stay out of the file.
  </p>
  <div class="inline">
    <select
      aria-label="What to export"
      value={picked?.id ?? ''}
      onchange={(e) => (picked = choices.find((a) => a.id === e.currentTarget.value) ?? null)}
    >
      <option value="">Everything</option>
      {#each choices as { id, name } (id)}<option value={id}>Only {name}</option>{/each}
    </select>
    <button type="button" onclick={save}>Export…</button>
    <button type="button" onclick={read}>Import…</button>
  </div>
  <div class="muted">{note}</div>
</div>
{#if found}<ImportDialog summary={found} onclose={() => (found = null)} />{/if}
