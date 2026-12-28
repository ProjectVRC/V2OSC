<script lang="ts">
  import { appState } from '#lib/state/app-state.svelte.js';
  import { picturesState } from '#lib/state/pictures-state.svelte.js';

  let { id }: { id: string } = $props();

  // One that wasn't available can be, once VRCX's database has been read.
  const reads = $derived(appState.snapshot?.vrcxReads);
  $effect(() => {
    void reads;
    void picturesState.load(id);
  });
</script>

<img class="thumb" alt="" src={picturesState.get(id)} />
