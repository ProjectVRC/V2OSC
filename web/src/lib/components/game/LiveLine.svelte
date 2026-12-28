<script lang="ts">
  import { appState } from '#lib/state/app-state.svelte.js';
  import { liveText, type LiveKey } from './live-text.js';

  let { about }: { about: LiveKey } = $props();
</script>

<div class="muted live">{liveText(about, appState.current.live)}</div>
