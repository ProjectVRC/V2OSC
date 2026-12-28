<script lang="ts">
  let { wake, words }: { wake: string; words: string } = $props();
</script>

<!-- A command as you would say it. -->
<span class="say">“{wake}, {words}”</span>
