<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import type { ClassValue } from 'svelte/elements';

  interface Props {
    /** app.css has the size and backdrop of each. */
    id: string;
    class?: ClassValue;
    /** Stop showing the component here. */
    onclose: () => void;
    /** Escape was pressed. Prevent the event to stay open. */
    oncancel?: (event: Event) => void;
    children: Snippet<[close: () => void]>;
  }

  let { id, class: className, onclose, oncancel, children }: Props = $props();

  let dialog: HTMLDialogElement;
  onMount(() => dialog.showModal());
</script>

<dialog bind:this={dialog} {id} class={className} {onclose} {oncancel}>
  {@render children(() => dialog.close())}
</dialog>
