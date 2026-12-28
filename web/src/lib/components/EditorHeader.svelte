<script lang="ts">
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import { libraryState } from '#lib/state/library-state.svelte.js';
  import { openEditor, type EditorPath } from '#lib/state/navigation.js';
  import type { EditorData } from '#lib/types/index.js';
  import type { Snippet } from 'svelte';
  import { logged } from '#lib/utils/error.js';
  import PageHeader from './PageHeader.svelte';
  import Thumbnail from './Thumbnail.svelte';

  interface Props {
    current: EditorData;
    path: EditorPath;
    /** Buttons before Save. */
    children?: Snippet;
  }

  let { current, path, children }: Props = $props();

  // What a save says is only for the page it was said on.
  $effect(() => {
    editorState.headers++;
    return () => {
      editorState.headers--;
      editorState.note = '';
    };
  });

  async function pick(event: Event & { currentTarget: HTMLSelectElement }) {
    const list = event.currentTarget;
    // Keeping your unsaved changes keeps the avatar, so the list goes back to it.
    if (!(await logged(openEditor(list.value, path))) && editorState.editing) {
      list.value = editorState.editing.id;
    }
  }
</script>

<PageHeader subtitle="Saved for this avatar ID.">
  {#snippet picture()}<Thumbnail id={current.id} />{/snippet}
  {#snippet title()}
    <select value={current.id} onchange={pick}>
      {#each libraryState.avatars as avatar (avatar.id)}
        <option value={avatar.id}>{avatar.name}</option>
      {/each}
    </select>
  {/snippet}
  {#snippet actions()}
    {@render children?.()}
    <button
      id="save"
      type="button"
      class="main"
      disabled={!editorState.dirty}
      onclick={() => editorState.save()}
    >
      {editorState.saveResult === 'saved'
        ? 'Saved ✓'
        : editorState.saveResult === 'failed'
          ? "Couldn't save"
          : 'Save'}
    </button>
  {/snippet}
</PageHeader>
<div class="warn" id="savenote">{editorState.note}</div>
