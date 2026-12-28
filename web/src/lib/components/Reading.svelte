<script lang="ts">
  import { editorState } from '#lib/state/editor-state.svelte.js';
  import type { Control, Parameter } from '#lib/types/index.js';

  let { control }: { control: Control | Parameter } = $props();

  // Plain text on purpose: scrolling past can't change anything.
  const text = $derived.by(() => {
    const raw =
      control.param && control.address ? editorState.readings?.[control.address] : undefined;
    if (raw === undefined || raw === null) return '–';
    if (control.type === 'Float') return Math.round(Number(raw) * 100) + '%';
    if (control.type === 'Int') return String(Number(raw));
    return ('inverted' in control && control.inverted ? !raw : !!raw) ? 'On' : 'Off';
  });
</script>

<span
  class="reading"
  title={editorState.readings ? 'Current value' : 'Wear this avatar to see its value'}
>
  {#if control.param}<small>{control.type}</small>{/if}<b>{text}</b>
</span>
