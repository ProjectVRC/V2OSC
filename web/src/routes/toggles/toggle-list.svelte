<script lang="ts">
  import MenuGroups from '#lib/components/MenuGroups.svelte';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { Control, EditorData } from '#lib/types/index.js';
  import { inCategory, menuOf } from './categories.js';
  import MenuName from './menu-name.svelte';
  import ToggleRow from './toggle-row.svelte';

  let { current, onadd }: { current: EditorData; onadd: () => void } = $props();

  const category = $derived(editorState.category);
  const list = $derived(inCategory(current.controls, category));
  const menu = $derived(menuOf(category));

  function removeAll() {
    const question =
      "Some of these are set for all avatars, so they'd be removed from all of them when you press Save. Continue?";
    if (list.some((c) => c.shared) && !window.confirm(question)) return;
    list.forEach((c) => (c.removed = true));
    editorState.changed();
  }
</script>

{#snippet rows(controls: Control[])}
  {#each controls as control (control)}<ToggleRow {current} {control} />{/each}
{/snippet}

{#if category === 'all'}
  <MenuGroups scope="edit:{current.id}" controls={list}>
    {#snippet children(controls)}{@render rows(controls)}{/snippet}
  </MenuGroups>
{:else if category === 'added'}
  {@render rows(list)}
  {#if !list.length}<p class="muted">Nothing added yet.</p>{/if}
  <div class="buttons"><button type="button" onclick={onadd}>+ Add control</button></div>
{:else if category === 'removed'}
  {@render rows(list)}
  {#if !list.length}<p class="muted">Nothing removed.</p>{/if}
{:else if menu !== null}
  {#if menu !== 'Other'}<MenuName {current} {menu} />{/if}
  <div class="tools">
    <button type="button" class="remove-all" onclick={removeAll}>Remove all of {menu}</button>
  </div>
  {@render rows(list)}
{/if}
