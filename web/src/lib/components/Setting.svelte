<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    name: string;
    note?: string;
    children: Snippet;
  }

  let { name, note, children }: Props = $props();
</script>

<!-- A line in a card: what it is on the left, the control for it on the right. -->
<div class="set">
  <div class="grow">
    <div>{name}</div>
    {#if note}<div class="muted">{note}</div>{/if}
  </div>
  {@render children()}
</div>
