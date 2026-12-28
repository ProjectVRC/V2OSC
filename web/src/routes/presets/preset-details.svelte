<script lang="ts">
  import Switch from '#lib/components/Switch.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { Control, EditorData, Preset, PresetStep } from '#lib/types/index.js';
  import { messageOf } from '#lib/utils/error.js';
  import { onDestroy, untrack } from 'svelte';
  import {
    copyPreset,
    describe,
    describeElsewhere,
    elsewhereSteps,
    extrasByParam,
  } from './preset-rules.js';

  interface Props {
    current: EditorData;
    usable: Control[];
    /** Show the component anew for another one, since "Other phrases" is filled in once. */
    preset: Preset;
  }

  let { current, usable, preset }: Props = $props();

  let sent = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(timer));

  const elsewhere = $derived(elsewhereSteps(preset));

  function takeOut(step: PresetStep) {
    preset.elsewhere = elsewhere.filter((other) => other !== step);
    editorState.changed();
  }
  async function tryIt() {
    const editing = current;
    const reply = await appState.api
      .applyPreset(
        editing.id,
        preset.name || '(unnamed)',
        $state.snapshot(preset.steps),
        $state.snapshot(extrasByParam(editing.controls))
      )
      .catch((error) => ({ ok: false, message: messageOf(error) }));
    if (editorState.editing !== editing) return; // another avatar was opened meanwhile
    editorState.note = reply.ok ? '' : reply.message;
    sent = reply.ok;
    clearTimeout(timer);
    timer = setTimeout(() => (sent = false), 1200);
  }
  function duplicate() {
    const at = current.presets.indexOf(preset) + 1;
    current.presets.splice(at, 0, copyPreset(preset, current.presets));
    editorState.selectedPreset = current.presets[at];
    editorState.changed();
  }
  function remove() {
    const everywhere = preset.global ? " It's removed from every avatar when you press Save." : '';
    if (!window.confirm(`Delete the preset "${preset.name || '(unnamed)'}"?${everywhere}`)) return;
    current.presets.splice(current.presets.indexOf(preset), 1);
    editorState.changed();
  }
</script>

<div class="field">Phrase to say</div>
<input
  value={preset.name}
  placeholder="e.g. beach day"
  oninput={(e) => {
    preset.name = e.currentTarget.value;
    editorState.changed();
  }}
/>
<div class="field">Other phrases</div>
<!-- Filled in once, because joining the list again would change the text while you type. -->
<input
  value={untrack(() => preset.also.join(', '))}
  placeholder="comma separated"
  oninput={(e) => {
    preset.also = e.currentTarget.value.split(',');
    editorState.changed();
  }}
/>
<div class="kv" title="Matches the same parameter, or a toggle with the same name">
  <span>Use on every avatar</span>
  <Switch
    checked={!!preset.global}
    onchange={(on) => {
      preset.global = on;
      editorState.changed();
    }}
  />
</div>
{#if elsewhere.length}
  <div class="field">Also set, for avatars that have them</div>
  <div class="others">
    {#each elsewhere as step (step)}
      <button type="button" title="Take it out of this preset" onclick={() => takeOut(step)}>
        {`${describeElsewhere(step)}  ✕`}
      </button>
    {/each}
  </div>
{/if}
<div class="field">This preset</div>
<div>{describe(preset, usable)}</div>
<div class="buttons">
  <button
    type="button"
    disabled={!editorState.worn}
    title={editorState.worn ? 'Apply it now' : 'Wear this avatar to try it'}
    onclick={tryIt}
  >
    {sent ? 'Sent' : 'Try'}
  </button>
  <button type="button" title="Make a copy to change" onclick={duplicate}>Duplicate</button>
  <button type="button" class="remove" onclick={remove}>Delete</button>
</div>
