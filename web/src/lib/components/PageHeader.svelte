<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string | Snippet;
    subtitle?: string;
    picture?: Snippet;
    actions?: Snippet;
  }

  let { title, subtitle, picture, actions }: Props = $props();
</script>

<div class="head">
  {@render picture?.()}
  <div class="title">
    {#if typeof title === 'string'}<h1>{title}</h1>{:else}{@render title()}{/if}
    {#if subtitle}<div class="muted">{subtitle}</div>{/if}
  </div>
  <div class="actions">{@render actions?.()}</div>
</div>
