<script lang="ts">
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { EditorData } from '#lib/types/index.js';
  import { categoryEntries, type Entry } from './categories.js';

  interface Props {
    current: EditorData;
    onpick: (category: string) => void;
  }

  let { current, onpick }: Props = $props();

  const entries = $derived(categoryEntries(current.controls));
</script>

{#snippet button({ category, text, count }: Entry)}
  <button
    type="button"
    class={['cat', { on: category === editorState.category }]}
    onclick={() => onpick(category)}
  >
    <span>{text}</span><span class="muted">{count}</span>
  </button>
{/snippet}

<div class="heading">From the avatar</div>
{#each entries.avatar as entry (entry.category)}{@render button(entry)}{/each}
<div class="heading">Yours</div>
{#each entries.yours as entry (entry.category)}{@render button(entry)}{/each}
