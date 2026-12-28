<script lang="ts">
  import { CHANGES } from '#lib/constants/changes.js';
</script>

{#each CHANGES as { version, lines } (version)}
  <h3>{version}</h3>
  <ul>
    {#each lines as line (line)}<li>{line}</li>{/each}
  </ul>
{/each}
