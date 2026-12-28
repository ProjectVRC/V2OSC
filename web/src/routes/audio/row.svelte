<script lang="ts">
  import type { Snippet } from 'svelte';

  let { name, children }: { name: string; children: Snippet } = $props();
</script>

<!-- A setting without a note. The ones with a note use Setting. -->
<div class="set"><span>{name}</span>{@render children()}</div>
