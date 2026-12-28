<script lang="ts">
  let { name, on = false }: { name: string; on?: boolean } = $props();
</script>

<!-- A picture of a toggle on Now wearing. -->
<span class={['fake', { on }]}>{name}<span class="sw"></span></span>
