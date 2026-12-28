<script lang="ts">
  import Thumbnail from '#lib/components/Thumbnail.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { libraryState } from '#lib/state/library-state.svelte.js';
  import { openEditor } from '#lib/state/navigation.js';
  import type { LibraryAvatar } from '#lib/types/index.js';
  import { logged, messageOf } from '#lib/utils/error.js';
  import { whenSeen } from '#lib/utils/when-seen.js';
  import { onDestroy } from 'svelte';
  import { dated, type SortOrder } from './library.js';

  let { avatar, order }: { avatar: LibraryAvatar; order: SortOrder } = $props();

  let seen = $state(false);
  let asked = $state(false);
  let problem = $state('');
  let timer: ReturnType<typeof setTimeout> | undefined;
  onDestroy(() => clearTimeout(timer));

  const worn = $derived(appState.snapshot?.avatar?.id === avatar.id);
  const date = $derived(dated(avatar, order));
  const tags = $derived([avatar.own && 'Yours', avatar.favorite && 'Favorite'].filter(Boolean));

  async function wear() {
    clearTimeout(timer);
    asked = true;
    await logged(appState.api.wear(avatar.id));
    timer = setTimeout(() => (asked = false), 3000);
  }
</script>

<div
  class={['card', 'av', { cur: worn }]}
  data-id={avatar.id}
  {@attach whenSeen(() => (seen = true))}
>
  {#if seen}<Thumbnail id={avatar.id} />{/if}
  <b>{avatar.name}</b>
  {#if avatar.author && !avatar.own}<span class="muted">By {avatar.author}</span>{/if}
  {#if date}<span class="muted">{date}</span>{/if}
  {#if tags.length}
    <div>
      {#each tags as tag (tag)}<span class="tag">{tag}</span>{/each}
    </div>
  {/if}
  <input
    value={avatar.voice}
    placeholder="voice name, e.g. {avatar.suggestion}"
    onchange={async (e) => {
      problem = await libraryState.setVoiceName(avatar, e.currentTarget.value).catch(messageOf);
    }}
  />
  <div class="warn">{problem}</div>
  <div class="actions">
    <button type="button" class={['wear', { main: !worn }]} disabled={worn} onclick={wear}>
      {worn ? 'Wearing now' : asked ? 'Asked…' : 'Wear'}
    </button>
    <button type="button" onclick={() => logged(openEditor(avatar.id, '/toggles'))}>
      Edit toggles
    </button>
  </div>
</div>
