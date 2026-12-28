<script lang="ts">
  import Modal from '#lib/components/Modal.svelte';
  import Reading from '#lib/components/Reading.svelte';
  import type { Control, EditorData, Parameter } from '#lib/types/index.js';
  import { onMount, untrack } from 'svelte';
  import { PickerState } from './picker-state.svelte.js';
  import { offer } from './picker.js';

  interface Props {
    current: EditorData;
    control: Control;
    /** Picks several things to change along with it, instead of the one it controls. */
    adding: boolean;
    onchoose: (chosen: Parameter[]) => void;
    onclose: () => void;
  }

  let { current, control, adding, onchoose, onclose }: Props = $props();

  // What is on offer stays the same while the picker is open.
  const picker = untrack(() => new PickerState(current.id, offer(current, control, adding)));

  let search: HTMLInputElement;
  let rows: HTMLElement;

  const names = $derived(picker.picked.map((p) => picker.offer.nameOf(p, true)));

  onMount(() => {
    search.focus();
    return () => picker.stop();
  });

  function accept(close: () => void) {
    if (!picker.picked.length) return;
    // Closing takes this component and its props away. What you chose is handed over after that,
    // when the page behind it can be focused again.
    const choose = onchoose;
    close();
    choose(picker.picked);
  }
  function find(text: string) {
    picker.search(text);
    rows.scrollTop = 0;
  }
  function openFolder(name: string) {
    picker.openFolder(name);
    rows.scrollTop = 0;
  }
</script>

<!-- Folders on the left, what's in them on the right, or flip it in VRChat and it's picked up. -->
<Modal id="picker" class={{ multi: adding }} {onclose}>
  {#snippet children(close)}
    <h1>
      {adding ? `Add to “${control.name.trim() || 'this toggle'}”` : 'Choose what it controls'}
    </h1>
    {#if adding}
      <span class="muted">
        Only {control.type} entries are listed, so they can all take the same value.
      </span>
    {/if}
    <div class="picktop">
      <input
        bind:this={search}
        placeholder="Search, e.g. mirror"
        aria-label="Search"
        value={picker.query}
        oninput={(e) => find(e.currentTarget.value)}
        onkeydown={(e) => {
          if (e.key === 'Enter' && picker.takeOnlyMatch()) accept(close);
        }}
      />
      <button
        type="button"
        class={{ on: picker.looking }}
        title="Flip the toggle in VRChat and it's picked up here"
        onclick={() => picker.toggleLooking()}
      >
        {picker.looking ? 'Stop looking' : '◉ Pick it in game'}
      </button>
    </div>
    <div class="picknote" role="status">{picker.note}</div>
    <div class="pickcols">
      <div>
        {#each picker.folders as folder (folder.name)}
          <button
            type="button"
            class={['cat', { on: folder.open }]}
            onclick={() => openFolder(folder.name)}
          >
            <span>{folder.name}</span><span class="muted">{folder.count}</span>
          </button>
        {/each}
      </div>
      <div bind:this={rows}>
        {#each picker.list as p (p)}
          <button
            type="button"
            class={['prow', { sel: picker.picked.includes(p) }]}
            aria-pressed={picker.picked.includes(p)}
            onclick={() => picker.choose(p)}
            ondblclick={adding ? undefined : () => accept(close)}
          >
            <span class="name" title={p.label}>{picker.offer.nameOf(p, picker.mixed)}</span>
            <Reading control={p} />
          </button>
        {:else}
          <p class="muted">
            {picker.offer.free.length
              ? 'Nothing matches.'
              : adding
                ? "There's nothing else of this type on this avatar."
                : 'Everything on this avatar is already a toggle.'}
          </p>
        {/each}
      </div>
    </div>
    <div class="pickfoot">
      <div class="muted">
        {#if names.length}
          {names.length > 1 ? `Picked ${names.length}:` : 'Picked:'} <b>{names.join(', ')}</b>
        {:else}
          Nothing picked yet
        {/if}
      </div>
      <button type="button" onclick={close}>Cancel</button>
      <button type="button" class="main" disabled={!names.length} onclick={() => accept(close)}>
        {!adding ? 'Use this' : names.length > 1 ? `Add ${names.length}` : 'Add'}
      </button>
    </div>
  {/snippet}
</Modal>
