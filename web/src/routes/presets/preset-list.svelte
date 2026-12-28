<script lang="ts">
  import { appState } from '#lib/state/app-state.svelte.js';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { Control, EditorData, OscValue, Preset } from '#lib/types/index.js';
  import { messageOf } from '#lib/utils/error.js';
  import { rearrange } from '#lib/utils/reorder.js';
  import { sortable } from '#lib/utils/sortable.js';
  import { describe, displayName, presetFromValues } from './preset-rules.js';

  interface Props {
    current: EditorData;
    usable: Control[];
    selected: Preset | null;
  }

  let { current, usable, selected }: Props = $props();

  function add(preset: Preset) {
    current.presets.push(preset);
    // Read back, because the editor holds a reactive version of what was pushed.
    editorState.selectedPreset = current.presets[current.presets.length - 1];
    editorState.changed();
  }
  async function addWorn() {
    const editing = current;
    let values: Record<string, OscValue> | null;
    try {
      values = await appState.api.currentValues(editing.id);
    } catch (error) {
      editorState.say(messageOf(error));
      return;
    }
    if (editorState.editing !== editing) return; // another avatar was opened meanwhile
    if (values) add(presetFromValues(usable, values));
    else window.alert('Wear this avatar first.');
  }
  function sort(order: Preset[]) {
    if (rearrange(current.presets, order)) editorState.changed({ presets_dragged: true });
  }
</script>

<div class="heading">Presets</div>
<!-- sortable adds its class itself, but a change to this list would wipe it if it weren't here too. -->
{#each current.presets as preset (preset)}
  <button
    type="button"
    class={['cat preset sortable', { on: preset === selected }]}
    title={describe(preset, usable)}
    onclick={() => (editorState.selectedPreset = preset)}
    {@attach sortable({ item: preset, onsort: sort })}
  >
    <span class="line">
      <span>{displayName(preset)}</span>
      {#if preset.global}<span class="tag">All</span>{/if}
    </span>
    <span class="muted">{describe(preset, usable)}</span>
  </button>
{/each}
<div class="buttons">
  <button type="button" onclick={() => add({ name: '', also: [], steps: [] })}>+ New preset</button>
  <button
    type="button"
    disabled={!editorState.worn}
    title={editorState.worn ? '' : 'Wear this avatar to use it'}
    onclick={addWorn}
  >
    + From what I'm wearing
  </button>
</div>
