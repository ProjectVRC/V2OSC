<script lang="ts">
  import { sortable } from '#lib/utils/sortable.js';

  // Rows as the editors draw them, for sortable.test.svelte.ts.
  interface Props {
    names: string[];
    fixed?: string[];
    onsort: (order: string[]) => void;
    onpick?: (name: string) => void;
  }
  let { names, fixed = [], onsort, onpick }: Props = $props();
  let selected = $state('');
</script>

<div class="pane">
  {#each names as name (name)}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div
      class={['item', { sel: selected === name }]}
      data-name={name}
      onclick={() => {
        selected = name;
        onpick?.(name);
      }}
      {@attach sortable({ item: name, enabled: !fixed.includes(name), onsort })}
    >
      {name}<button>Restore {name}</button>
    </div>
  {/each}
  <p>after the rows</p>
</div>
