<script lang="ts">
  let { name, pick = '' }: { name: string; pick?: '' | 'on' | 'off' } = $props();

  const choices = [
    { text: 'No change', kind: '' },
    { text: 'On', kind: 'on' },
    { text: 'Off', kind: 'off' },
  ];
</script>

<!-- A picture of one item in a preset. app.css keeps its buttons from being clicked. -->
<div class={['tile', { changed: pick }]}>
  <b>{name}</b>
  <div class="seg">
    {#each choices as { text, kind } (kind)}
      <button type="button" tabindex="-1" class={[kind === pick && `pick ${kind}`]}>
        {text}
      </button>
    {/each}
  </div>
</div>
