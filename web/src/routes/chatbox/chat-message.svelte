<script lang="ts">
  import { appState } from '#lib/state/app-state.svelte.js';
  import { answer } from '#lib/state/game-state.svelte.js';
  import { chatEditor, type EditedRow } from './chat-editor.svelte.js';
  import { keepToLimit } from './line-limit.js';

  let { row }: { row: EditedRow } = $props();

  let full = $state(false); // its own line, so saving doesn't wipe it

  function remove() {
    if (row.text && !window.confirm(`Delete the message “${row.text}”?`)) return;
    chatEditor.remove(row);
  }
</script>

<div class="message">
  <input
    value={row.say}
    maxlength={60}
    placeholder="what you say (optional)"
    aria-label="What you say"
    oninput={(e) => chatEditor.type(row, { say: e.currentTarget.value })}
    onchange={() => chatEditor.flush()}
  />
  <textarea
    value={row.text}
    maxlength={144}
    rows={2}
    placeholder="what appears in the chatbox"
    aria-label="What appears in the chatbox"
    oninput={(e) => {
      full = !keepToLimit(e.currentTarget, row.text);
      if (!full) chatEditor.type(row, { text: e.currentTarget.value });
    }}
    onchange={() => chatEditor.flush()}></textarea>
  <div class="actions">
    <button
      type="button"
      onclick={async () => (chatEditor.note = await answer(appState.api.sendChat(row.text)))}
    >
      Send
    </button>
    <button type="button" title="Delete" onclick={remove}>✕</button>
  </div>
  <div class="warn">{full ? "VRChat's chatbox holds 9 lines, so that didn't fit." : ''}</div>
  <div class="warn">{row.problem}</div>
</div>
