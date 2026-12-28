<script lang="ts">
  import Reading from '#lib/components/Reading.svelte';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { Control, EditorData } from '#lib/types/index.js';
  import { rearrange } from '#lib/utils/reorder.js';
  import { sortable } from '#lib/utils/sortable.js';

  let { current, control }: { current: EditorData; control: Control } = $props();

  const select = () => (editorState.selectedControl = control);

  function key(event: KeyboardEvent) {
    if (event.target !== event.currentTarget) return;
    if (event.key !== 'Enter' && event.key !== ' ') return;
    event.preventDefault();
    select();
  }
  function sort(order: Control[]) {
    if (rearrange(current.controls, order)) editorState.changed({ dragged: true });
  }
  function restore(event: MouseEvent) {
    event.stopPropagation();
    control.removed = false;
    editorState.changed();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_no_noninteractive_tabindex -->
<div
  class={['item', { sel: control === editorState.selectedControl, off: control.use === false }]}
  tabindex="0"
  onclick={select}
  onkeydown={key}
  {@attach sortable({ item: control, enabled: !control.removed, onsort: sort })}
>
  <span class="name">{control.name || '(new control)'}</span>
  {#if control.extra?.length}
    <span class="tag" title="Changes more than one thing">+{control.extra.length}</span>
  {/if}
  {#if control.shared}<span class="tag">All avatars</span>{/if}
  {#if control.use === false}<span class="muted">voice off</span>{/if}
  <Reading {control} />
  {#if control.removed}<button type="button" onclick={restore}>Restore</button>{/if}
</div>
