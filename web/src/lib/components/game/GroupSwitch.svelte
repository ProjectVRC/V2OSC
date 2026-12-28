<script lang="ts">
  import type { GroupVoice } from '#lib/state/game-state.svelte.js';
  import Switch from '../Switch.svelte';

  let { voice, title }: { voice: GroupVoice; title: string } = $props();
</script>

<Switch checked={voice.on} onchange={(on) => voice.set(on)} {title} />
