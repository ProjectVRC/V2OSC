<script lang="ts">
  let { text, label, kind }: { text: string; label: string; kind: 'a' | 'b' | 'c' } = $props();
</script>

<!-- One part of a spoken command, with what it is underneath. -->
<div class="part"><b class={kind}>{text}</b><small>{label}</small></div>
