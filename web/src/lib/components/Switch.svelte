<script lang="ts">
  interface Props {
    checked: boolean;
    onchange: (checked: boolean) => void;
    /** Read out, and shown on hover. */
    title?: string;
  }

  let { checked, onchange, title = '' }: Props = $props();
</script>

<button
  type="button"
  class={['sw', { on: checked }]}
  role="switch"
  aria-checked={checked}
  aria-label={title || undefined}
  {title}
  onclick={() => onchange(!checked)}
></button>
