<script lang="ts">
  import EditorHeader from '#lib/components/EditorHeader.svelte';
  import EmptyPage from '#lib/components/EmptyPage.svelte';
  import ResizeHandle from '#lib/components/ResizeHandle.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { Control, Parameter } from '#lib/types/index.js';
  import { messageOf } from '#lib/utils/error.js';
  import { settle } from './categories.js';
  import CategoryList from './category-list.svelte';
  import { newControl, pointAt } from './controls.js';
  import Inspector from './inspector.svelte';
  import PickerDialog from './picker-dialog.svelte';
  import ToggleList from './toggle-list.svelte';

  let middle = $state<HTMLElement>();
  let picking = $state.raw<{
    control: Control;
    adding: boolean;
    onchoose: (chosen: Parameter[]) => void;
  } | null>(null);

  const current = $derived(editorState.editing);
  const selected = $derived(editorState.selectedControl);

  // Before drawing, so a menu that just became empty is never shown.
  $effect.pre(() => {
    if (!current) return;
    const shown = settle(current.controls, editorState.category, editorState.selectedControl);
    editorState.category = shown.category;
    editorState.selectedControl = shown.selected;
  });

  function pickCategory(category: string) {
    editorState.category = category;
    editorState.selectedControl = null;
    if (middle) middle.scrollTop = 0;
  }
  function addControl() {
    if (!current) return;
    current.controls.push(newControl());
    editorState.category = 'added';
    editorState.selectedControl = current.controls.at(-1) ?? null;
    editorState.changed();
  }
  async function reset() {
    const editing = current;
    const question =
      'Reset the menu toggles? Your renames, other words and extra things on a toggle go, voice is turned back on and removed toggles return. Controls you added, rows set to All avatars and your presets stay. Nothing is saved until you press Save.';
    if (!editing || !window.confirm(question)) return;
    let controls: Control[] | null;
    try {
      controls = await editorState.locked(() =>
        appState.api.defaults(editing.id, $state.snapshot(editing.controls))
      );
    } catch (error) {
      editorState.say(messageOf(error));
      return;
    }
    if (!controls || editorState.editing !== editing) return;
    editing.controls = controls;
    editorState.selectedControl = null;
    editorState.changed();
  }
  function openPicker(control: Control, adding: boolean) {
    picking = { control, adding, onchoose: (chosen) => choose(control, adding, chosen) };
  }
  function choose(control: Control, adding: boolean, chosen: Parameter[]) {
    if (!current) return;
    if (adding) {
      control.extra = [...(control.extra ?? []), ...chosen.map((p) => p.param)];
      editorState.changed();
    } else if (pointAt(control, chosen[0], current.params)) {
      editorState.changed();
    }
    document.getElementById(adding ? 'addextra' : 'target')?.focus();
  }
</script>

{#if current}
  <EditorHeader {current} path="/toggles">
    <button type="button" title="Back to the automatic names" onclick={reset}>Reset names</button>
    <button type="button" onclick={addControl}>+ Add control</button>
  </EditorHeader>
  {#key current.id}
    <div class="split">
      <div class="pane left"><CategoryList {current} onpick={pickCategory} /></div>
      <ResizeHandle name="editLeft" />
      <div class="pane mid" bind:this={middle}>
        <ToggleList {current} onadd={addControl} />
      </div>
      <ResizeHandle name="editRight" side="after" />
      <div class="pane right">
        {#if selected}
          <Inspector
            {current}
            control={selected}
            onpick={(adding) => openPicker(selected, adding)}
          />
        {:else}
          <span class="muted">Pick a toggle to change it.</span>
        {/if}
      </div>
    </div>
  {/key}
  {#if picking}
    <PickerDialog {current} {...picking} onclose={() => (picking = null)} />
  {/if}
{:else}
  <EmptyPage
    title="Edit toggles"
    text={editorState.error || 'Pick an avatar on the Avatars page.'}
  />
{/if}
