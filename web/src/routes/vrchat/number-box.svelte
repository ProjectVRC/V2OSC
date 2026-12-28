<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';

  interface Props extends HTMLInputAttributes {
    label: string;
    /** Gets null for an empty box, which does nothing unless `emptyToo`. */
    send: (value: number | null) => void;
    emptyToo?: boolean;
  }

  let { label, send, emptyToo = false, ...rest }: Props = $props();

  let box: HTMLInputElement;

  function go() {
    // Something that isn't a number reads as empty too, so it must not pass for "none".
    if (box.validity.badInput || (box.value === '' && !emptyToo)) return;
    send(box.value === '' ? null : Number(box.value));
  }
</script>

<div class="number">
  <input
    {...rest}
    bind:this={box}
    type="number"
    aria-label={label}
    onkeydown={(e) => {
      if (e.key === 'Enter') go();
    }}
  />
  <button type="button" onclick={go}>{label}</button>
</div>
