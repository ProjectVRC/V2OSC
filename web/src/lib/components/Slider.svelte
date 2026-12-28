<script lang="ts">
  import { logged } from '#lib/utils/error.js';
  import type { HTMLInputAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLInputAttributes, 'value' | 'onchange'> {
    /** What the program reports, in percent. */
    value: number;
    /** Resolves once `value` is what came of it, also when that is the old one. */
    onchange: (value: number) => Promise<unknown>;
  }

  let { value, onchange, ...rest }: Props = $props();

  // Where you put it. It counts while you hold the slider or a change is on its way, whatever is
  // reported meanwhile. After that the slider shows what is reported again.
  let mine = $state<number | null>(null);
  let held = false;
  let sending = false;
  let next: number | null = null;
  const shown = $derived(mine ?? value);

  function settle() {
    if (!held && !sending) mine = null;
  }
  function start() {
    held = true;
    mine = shown;
  }
  function stop() {
    if (!held) return;
    held = false;
    // The change event comes right after this, unless you put it back where it was.
    setTimeout(settle);
  }
  /** One at a time, so the last one wins. Those it overtook aren't worth sending. */
  async function send(to: number) {
    mine = next = to;
    if (sending) return;
    sending = true;
    while (next !== null) {
      const now = next;
      next = null;
      await logged(onchange(now));
    }
    sending = false;
    settle();
  }
</script>

<svelte:window onpointerup={stop} onpointercancel={stop} />

<input
  {...rest}
  type="range"
  min="0"
  max="100"
  value={shown}
  onpointerdown={start}
  oninput={(e) => (mine = Number(e.currentTarget.value))}
  onchange={(e) => send(Number(e.currentTarget.value))}
/>
<span class="muted">{shown}%</span>
