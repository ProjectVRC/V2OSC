<script lang="ts">
  import type { LiveControl } from './now-wearing.js';

  let { control, onpress }: { control: LiveControl; onpress: (value: boolean) => void } = $props();

  // VRChat reports a value only once it has changed, so until then it isn't known.
  const known = $derived(control.value !== null && control.value !== undefined);
</script>

<button
  type="button"
  class={['trow', !known ? 'unknown' : control.value ? 'on' : '']}
  id="row:{control.param}"
  onclick={() => onpress(!control.value)}
>
  <span>{control.name}</span><span class="sw"></span>
</button>
