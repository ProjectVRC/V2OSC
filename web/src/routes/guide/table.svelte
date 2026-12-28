<script lang="ts">
  import type { Snippet } from 'svelte';

  let { children }: { children: Snippet } = $props();
</script>

<!-- Rows of two cells: what you say or click, and what it does. -->
<table><tbody>{@render children()}</tbody></table>
