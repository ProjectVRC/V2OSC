<script lang="ts">
  import PageHeader from '#lib/components/PageHeader.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { libraryState } from '#lib/state/library-state.svelte.js';
  import { allowedSorts, arrange } from './library.js';
  import AvatarCard from './avatar-card.svelte';

  const settings = $derived(appState.settings);
  const sorts = $derived(allowedSorts(settings));

  let search = $state('');
  let sort = $state(appState.settings.sort);
  const order = $derived(sorts.find(({ id }) => id === sort) ?? sorts[0]);

  let grid: HTMLElement;
  let list = $state.raw(libraryState.avatars);
  const shown = $derived(arrange(list, search, order));

  $effect(() => {
    const latest = libraryState.avatars;
    // Fresh details wait for the next look when you're busy with a card.
    if (!grid.contains(document.activeElement)) list = latest;
  });

  async function chooseOrder(id: string) {
    sort = id;
    list = libraryState.avatars;
    await appState.setSetting('sort', id);
  }
</script>

<PageHeader
  title="Avatars"
  subtitle="Give an avatar a voice name, then say “{settings.wake}, wear …”. “{settings.wake}, switch back” returns to the last one."
/>
<div class="warn" id="notice">{appState.current.notice}</div>
<div class="findbar">
  <input
    class="wide"
    placeholder="Search avatars"
    bind:value={search}
    oninput={() => (list = libraryState.avatars)}
  />
  <select title="Sort by" value={order.id} onchange={(e) => chooseOrder(e.currentTarget.value)}>
    {#each sorts as { id, name } (id)}<option value={id}>{name}</option>{/each}
  </select>
</div>
<div class="avatars" bind:this={grid}>
  <!-- Keyed by the object, so a list that was read again gets new cards. -->
  {#each shown as avatar (avatar)}<AvatarCard {avatar} {order} />{/each}
</div>
