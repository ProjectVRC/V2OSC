<script lang="ts">
  import Slider from '#lib/components/Slider.svelte';
  import type { LiveControl } from './now-wearing.js';

  interface Props {
    control: LiveControl;
    onpress: (value: number) => Promise<unknown>;
  }

  let { control, onpress }: Props = $props();
</script>

<div class="trow">
  <span>{control.name}</span>
  <Slider
    id="slide:{control.param}"
    aria-label={control.name}
    value={Math.round((Number(control.value) || 0) * 100)}
    onchange={(percent) => onpress(percent / 100)}
  />
</div>
