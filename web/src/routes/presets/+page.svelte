<script lang="ts">
  import EditorHeader from '#lib/components/EditorHeader.svelte';
  import EmptyPage from '#lib/components/EmptyPage.svelte';
  import ResizeHandle from '#lib/components/ResizeHandle.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import { usableControls } from './preset-rules.js';
  import PresetDetails from './preset-details.svelte';
  import PresetList from './preset-list.svelte';
  import PresetSteps from './preset-steps.svelte';

  const current = $derived(editorState.editing);
  const usable = $derived(usableControls(current?.controls ?? []));
  const selected = $derived.by(() => {
    const presets = current?.presets ?? [];
    const chosen = editorState.selectedPreset;
    return chosen && presets.includes(chosen) ? chosen : (presets[0] ?? null);
  });
  const hint = $derived(
    `A preset sets several things with one phrase. Press “+ New preset”, then say “${appState.settings.wake},” and its phrase.`
  );

  // Falling back to the first preset selects it, so it stays selected when you drag it down.
  $effect.pre(() => {
    if (current) editorState.selectedPreset = selected;
  });
</script>

{#if current}
  <EditorHeader {current} path="/presets" />
  <div class="split presets">
    <div class="pane left"><PresetList {current} {usable} {selected} /></div>
    <ResizeHandle name="presetLeft" />
    <div class="pane mid">
      {#if selected}
        {#key current.id}<PresetSteps id={current.id} preset={selected} {usable} />{/key}
      {:else}
        <p class="muted">{hint}</p>
      {/if}
    </div>
    <ResizeHandle name="presetRight" side="after" />
    <div class="pane right">
      {#if selected}
        {#key selected}<PresetDetails {current} {usable} preset={selected} />{/key}
      {/if}
    </div>
  </div>
{:else}
  <EmptyPage title="Presets" text={editorState.error || 'Pick an avatar on the Avatars page.'} />
{/if}
