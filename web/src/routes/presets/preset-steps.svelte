<script lang="ts">
  import MenuGroups from '#lib/components/MenuGroups.svelte';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { Control, Preset } from '#lib/types/index.js';
  import { untrack } from 'svelte';
  import { boxText, boxValue, countSteps, highest, setStep, stepFor } from './preset-rules.js';

  interface Props {
    /** The avatar being edited. Show the component anew for another one. */
    id: string;
    preset: Preset;
    usable: Control[];
  }

  let { id, preset, usable }: Props = $props();

  const CHOICES = [
    ['No change', null, ''],
    ['On', true, 'on'],
    ['Off', false, 'off'],
  ] as const;

  // A menu that opened because a preset sets something in it stays open. Going by the steps as they
  // are now would close it under your hand when you clear the last one.
  const seen: Record<string, true> = {};
  function openFor(controls: Control[]) {
    for (const step of preset.steps) seen[step.param] = true;
    return controls.some((c) => seen[c.param]);
  }

  function choose(control: Control, value: boolean | number | null) {
    setStep(preset, control, value);
    editorState.changed();
  }
  function isPicked(control: Control, value: boolean | null) {
    const step = stepFor(preset, control);
    return value === null ? !step : !!step && !!step.value === value;
  }
  function changes(controls: Control[]) {
    const count = countSteps(preset, controls);
    return count ? `${count} will change` : '';
  }
</script>

<MenuGroups scope="preset:{id}" controls={usable} openIf={openFor}>
  {#snippet note(controls)}<span class="changes">{changes(controls)}</span>{/snippet}
  {#snippet children(controls)}
    {#each controls as control (control)}
      <div class={['steprow', { changed: stepFor(preset, control) }]}>
        <span>{control.name}</span>
        {#if control.type === 'Bool'}
          <div class="seg">
            {#each CHOICES as [text, value, kind] (text)}
              <button
                type="button"
                class={isPicked(control, value) ? ['pick', kind] : ''}
                onclick={() => choose(control, value)}
              >
                {text}
              </button>
            {/each}
          </div>
        {:else}
          <!-- Filled in once for each preset, so a half-typed number isn't rewritten. -->
          {#key preset}
            <input
              type="number"
              min="0"
              max={highest(control)}
              placeholder="no change"
              title="0 to {highest(control)}, or blank to leave it alone"
              value={untrack(() => boxText(preset, control))}
              oninput={(e) => choose(control, boxValue(control, e.currentTarget.value))}
            />
          {/key}
        {/if}
      </div>
    {/each}
  {/snippet}
</MenuGroups>
