<script lang="ts">
  import PageHeader from '#lib/components/PageHeader.svelte';
  import { SIZES, THEMES } from '#lib/constants/themes.js';
  import { appState } from '#lib/state/app-state.svelte.js';
</script>

<PageHeader title="Themes" subtitle="Click one to use it." />
<div class="card narrow">
  <div class="set">
    <span>Text and button size</span>
    <div class="seg">
      {#each SIZES as { id, name } (id)}
        <button
          type="button"
          class={[(appState.settings.size || '') === id && 'pick on']}
          onclick={() => appState.setSetting('size', id)}
        >
          {name}
        </button>
      {/each}
    </div>
  </div>
</div>
<div class="themes">
  {#each THEMES as { id, name, note } (id)}
    <!-- data-theme shows each one in its own colours. -->
    <button
      type="button"
      class={['theme', { cur: appState.settings.theme === id }]}
      data-theme={id}
      onclick={() => appState.setSetting('theme', id)}
    >
      <span class="prev">
        <i></i>
        <div><span></span><span class="no"></span><span></span></div>
      </span>
      <b>{name}</b>
      <div class="muted">{note}</div>
    </button>
  {/each}
</div>
