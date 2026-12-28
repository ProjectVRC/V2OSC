<script lang="ts">
  import Reading from '#lib/components/Reading.svelte';
  import Switch from '#lib/components/Switch.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { Control, EditorData } from '#lib/types/index.js';
  import { messageOf } from '#lib/utils/error.js';
  import { inCategory, neighbour } from './categories.js';
  import { example, extrasOf, removeQuestion, targetText, wordsText } from './controls.js';

  interface Props {
    current: EditorData;
    control: Control;
    /** Opens the picker, for what it controls or for more to change along with it. */
    onpick: (adding: boolean) => void;
  }

  let { current, control, onpick }: Props = $props();

  let typedWords = $state('');
  // Belongs to the toggle it was pressed for, since you can select another one meanwhile.
  let tested = $state.raw<{ control: Control; text: string } | null>(null);

  const extras = $derived(extrasOf(current, control));

  async function test() {
    const mine = control;
    const text = await appState.api
      .tryParam(current.id, mine.param, [...(mine.extra ?? [])])
      .catch(messageOf);
    const result = { control: mine, text };
    tested = result;
    setTimeout(() => {
      if (tested === result) tested = null;
    }, 1200);
  }
  function removeExtra(saved: string) {
    control.extra = control.extra?.filter((extra) => extra !== saved);
    editorState.changed();
  }
  function restore() {
    control.removed = false;
    editorState.changed();
  }
  function remove() {
    const gone = control;
    const question = removeQuestion(gone);
    if (question && !window.confirm(question)) return;
    const next = neighbour(inCategory(current.controls, editorState.category), gone);
    if (gone.custom) {
      if (gone.shared) editorState.deletedShared(gone.source || gone.param);
      current.controls.splice(current.controls.indexOf(gone), 1);
    } else {
      gone.removed = true;
    }
    editorState.selectedControl = next;
    editorState.changed();
  }
</script>

{#snippet field(text: string)}
  <!-- svelte-ignore a11y_label_has_associated_control -->
  <label class="field">{text}</label>
{/snippet}

<h1>{control.name || 'New control'}</h1>
{@render field('Name you say')}
<input
  placeholder="name"
  value={control.name}
  oninput={(e) => {
    control.name = e.currentTarget.value;
    editorState.changed();
  }}
/>
{@render field('Other words')}
<input
  placeholder="comma separated"
  value={wordsText(typedWords, control.also)}
  oninput={(e) => {
    typedWords = e.currentTarget.value;
    control.also = typedWords.split(',');
    editorState.changed();
  }}
/>
{@render field('Controls')}
{#if control.custom}
  <button id="target" type="button" class="target" onclick={() => onpick(false)}>
    {targetText(current.params, control.param, true)}
  </button>
{:else}
  <span class="muted">{targetText(current.params, control.param, false)}</span>
{/if}
{@render field('Also changes')}
{#each extras as { saved, text, parameter } (saved)}
  <div class="extra" title={parameter ? parameter.label : "This avatar doesn't have it"}>
    <span class={['name', { muted: !parameter }]}>{text}</span>
    {#if parameter}
      <Reading control={parameter} />
    {:else}
      <span class="muted">not on this avatar</span>
    {/if}
    <button
      type="button"
      title="Stop changing it"
      aria-label="Remove {text}"
      onclick={() => removeExtra(saved)}
    >
      ✕
    </button>
  </div>
{/each}
{#if extras.length}
  <p class="muted hint">They all get the same value. For different values, use a preset.</p>
{/if}
<div class="buttons">
  <button
    id="addextra"
    type="button"
    disabled={!control.param}
    title={control.param
      ? 'Something else that changes along with it'
      : 'Choose what it controls first'}
    onclick={() => onpick(true)}
  >
    + Add another
  </button>
</div>
<div class="kv"><span>Current value</span><Reading {control} /></div>
<div class="kv">
  <span>Voice can use it</span>
  <Switch
    checked={control.use !== false}
    onchange={(on) => {
      control.use = on;
      editorState.changed();
    }}
  />
</div>
<div
  class="kv"
  title="Its name, other words, extras, voice setting and removal apply on every avatar that has it"
>
  <span>All avatars</span>
  <Switch
    checked={!!control.shared}
    onchange={(on) => {
      control.shared = on;
      editorState.changed();
    }}
  />
</div>
{@render field('To change it, say')}
<div class="example say">{example(control, appState.settings.wake)}</div>
<div class="buttons">
  <button
    type="button"
    disabled={!control.param}
    title="Switches it in game. Press again to switch back."
    onclick={test}
  >
    {tested?.control === control ? tested.text : 'Test'}
  </button>
  {#if control.removed}
    <button type="button" onclick={restore}>Restore</button>
  {:else}
    <button type="button" class="remove" onclick={remove}>Remove</button>
  {/if}
</div>
