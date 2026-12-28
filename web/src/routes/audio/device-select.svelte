<script lang="ts">
  import { appState } from '#lib/state/app-state.svelte.js';

  interface Props {
    /** The setting it changes. */
    key: 'mic' | 'speaker';
    /** What is connected now. */
    found: string[];
    /** The system's default, or "" when it isn't known. */
    current: string;
  }

  let { key, found, current }: Props = $props();

  const chosen = $derived(appState.settings[key]);
</script>

<select
  id="device-{key}"
  value={chosen}
  onchange={(e) => appState.setSetting(key, e.currentTarget.value)}
>
  <option value="">{current ? `System default: ${current}` : 'System default'}</option>
  {#if chosen && !found.includes(chosen)}
    <option value={chosen}>{chosen} (not connected)</option>
  {/if}
  {#each new Set(found) as name (name)}<option value={name}>{name}</option>{/each}
</select>
