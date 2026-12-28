<script lang="ts" module>
  // Still there when you come back to the page.
  let search = $state('');
</script>

<script lang="ts">
  import EmptyPage from '#lib/components/EmptyPage.svelte';
  import MenuGroups from '#lib/components/MenuGroups.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Thumbnail from '#lib/components/Thumbnail.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { openEditor } from '#lib/state/navigation.js';
  import type { Preset } from '#lib/types/index.js';
  import { logged } from '#lib/utils/error.js';
  import { few, keyed, matching } from './now-wearing.js';
  import SliderRow from './slider-row.svelte';
  import SwitchRow from './switch-row.svelte';

  const snapshot = $derived(appState.current);
  const avatar = $derived(snapshot.avatar);
  const wake = $derived(snapshot.settings.wake);
  const wanted = $derived(search.trim().toLowerCase());
  const shown = $derived(matching(snapshot.controls, wanted));

  const press = (id: string, param: string, value: boolean | number) =>
    appState.act(() => appState.api.press(id, param, value));
  const apply = (id: string, preset: Preset) =>
    appState.act(() => appState.api.applyPreset(id, preset.name, preset.steps, null));
</script>

{#if !avatar}
  <EmptyPage title="No avatar yet" text="Start VRChat with OSC on, then switch avatars once." />
{:else}
  <PageHeader title={avatar.name} subtitle="{snapshot.controls.length} controls · say “{wake}, …”">
    {#snippet picture()}<Thumbnail id={avatar.id} />{/snippet}
    {#snippet actions()}
      <input id="search" class="search" placeholder="Search toggles" bind:value={search} />
    {/snippet}
  </PageHeader>
  <div class="card heard">
    {snapshot.heard
      ? `Heard: “${snapshot.heard}”`
      : `Try: “${wake}, …” then a name and “on” or “off”`}
  </div>
  {#if snapshot.notice}<div class="warn">{snapshot.notice}</div>{/if}
  {#if snapshot.status.warn.length}
    <div class="warn">
      The recognizer doesn't know: {few(snapshot.status.warn)}. Rename those if you want to say
      them.
    </div>
  {/if}
  {#if snapshot.clashes.length}
    <div class="warn">
      Shared names, so say the menu first (e.g. “top dress”): {few(snapshot.clashes)}
    </div>
  {/if}
  {#if !avatar.loaded}
    <p>
      VRChat hasn't written a file for this avatar yet. Check OSC is on, then switch to another
      avatar and back.
    </p>
  {:else if !snapshot.controls.length}
    <p>
      This avatar has no menu names in its file. <button
        type="button"
        onclick={() => logged(openEditor(avatar.id, '/toggles'))}
      >
        Add controls
      </button>
    </p>
  {/if}
  {#if snapshot.presets.length}
    <div class="chips">
      <!-- eslint-disable-next-line svelte/require-each-key -- two presets can have the same name -->
      {#each snapshot.presets as preset}
        <button
          type="button"
          title="Say “{wake}, {preset.name}”"
          onclick={() => apply(avatar.id, preset)}
        >
          ★ {preset.name}
        </button>
      {/each}
    </div>
  {/if}
  {#if shown.length}
    <MenuGroups
      scope={wanted ? `search:${wanted}` : `now:${avatar.id}`}
      controls={shown}
      remember={!wanted}
      columns
    >
      {#snippet children(list)}
        {#each keyed(list) as { key, control } (`${avatar.id}/${key}`)}
          {#if control.type === 'Float'}
            <SliderRow {control} onpress={(value) => press(avatar.id, control.param, value)} />
          {:else}
            <SwitchRow {control} onpress={(value) => press(avatar.id, control.param, value)} />
          {/if}
        {/each}
      {/snippet}
    </MenuGroups>
  {:else if wanted}
    <p class="muted">No toggle matches that.</p>
  {/if}
{/if}
