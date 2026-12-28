<script lang="ts">
  import { appState } from '#lib/state/app-state.svelte.js';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { EditorData } from '#lib/types/index.js';
  import { messageOf } from '#lib/utils/error.js';
  import { menuCategory } from './categories.js';

  let { current, menu }: { current: EditorData; menu: string } = $props();

  // What you type, until another menu is shown.
  let text = $derived(menu);

  // Takes effect at once, so it waits until there's nothing unsaved.
  async function rename() {
    const editing = current;
    if (text.trim() === menu) return;
    if (editorState.dirty) {
      window.alert('Save your changes first, then rename the menu.');
      return;
    }
    try {
      const reply = await editorState.locked(() => appState.api.renameMenu(editing.id, menu, text));
      if (editorState.editing !== editing) return;
      if (reply.editor) {
        editorState.category = menuCategory(reply.name);
        editorState.adopt(reply.editor);
      }
      editorState.say(reply.warning);
      text = reply.name; // the menu can have kept the name it had
    } catch (error) {
      editorState.say(messageOf(error));
    }
  }
</script>

<div class="menuname">
  <input
    maxlength="40"
    aria-label="Menu name"
    title="Applies on every avatar with this menu. Leave empty for the original name."
    bind:value={text}
    onkeydown={(e) => {
      if (e.key === 'Enter') void rename();
    }}
  />
  <button type="button" onclick={rename}>Rename menu</button>
</div>
