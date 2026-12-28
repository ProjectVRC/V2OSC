<script lang="ts">
  import { columnsState, type ColumnName } from '#lib/state/columns-state.svelte.js';

  interface Props {
    name: ColumnName;
    /** The column it changes: the one before it, or the one after it. */
    side?: 'before' | 'after';
  }

  let { name, side = 'before' }: Props = $props();

  let line: HTMLElement;
  let dragging = $state(false);
  let from = 0;
  let startX = 0;
  let zoom = 1;

  const sign = $derived(side === 'before' ? 1 : -1);
  // What you see, even if the window has squeezed it.
  const width = () =>
    ((side === 'before' ? line.previousElementSibling : line.nextElementSibling) as HTMLElement)
      .offsetWidth;

  function start(event: PointerEvent) {
    if (event.button) return;
    event.preventDefault();
    try {
      line.setPointerCapture(event.pointerId);
    } catch {
      // The pointer is already gone again.
    }
    zoom = parseFloat(getComputedStyle(document.body).zoom) || 1;
    from = width();
    startX = event.clientX;
    dragging = true;
  }
  function move(event: PointerEvent) {
    if (dragging) columnsState.resize(name, from + (sign * (event.clientX - startX)) / zoom);
  }
  function stop() {
    if (!dragging) return;
    dragging = false;
    void columnsState.keep();
  }
  function reset() {
    columnsState.reset(name);
    void columnsState.keep();
  }
  function key(event: KeyboardEvent) {
    const step = { ArrowLeft: -16, ArrowRight: 16 }[event.key];
    if (!step) return;
    event.preventDefault();
    columnsState.resize(name, width() + sign * step);
    void columnsState.keep();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  bind:this={line}
  class={['grip', name, { on: dragging }]}
  role="separator"
  aria-orientation="vertical"
  tabindex="0"
  title="Drag to resize · double-click to reset"
  onpointerdown={start}
  onpointermove={move}
  onpointerup={stop}
  onlostpointercapture={stop}
  ondblclick={reset}
  onkeydown={key}
></div>
