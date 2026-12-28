<script lang="ts" module>
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';

  // Which menus you opened or closed, by scope and menu. Kept while the program runs.
  const openGroups = new SvelteMap<string, boolean>();
</script>

<script lang="ts" generics="T extends { menu: string; main?: boolean }">
  import type { Snippet } from 'svelte';

  interface Props {
    /** Keeps what you opened apart, e.g. "edit:<avatar id>". Give each search its own. */
    scope: string;
    controls: T[];
    /** The rows of one menu. */
    children: Snippet<[controls: T[], menu: string]>;
    /** Beside the menu's name. */
    note?: Snippet<[controls: T[]]>;
    /** Open to begin with, also in a long list. */
    openIf?: (controls: T[]) => boolean;
    /** False opens everything and forgets it again, as for search results. */
    remember?: boolean;
    /** Lays the menus out side by side. */
    columns?: boolean;
  }

  let {
    scope,
    controls,
    children,
    note,
    openIf,
    remember = true,
    columns = false,
  }: Props = $props();

  // Closed while nothing is remembered. Another scope, or remembering again, forgets it.
  const closed = $derived.by(() => {
    void [scope, remember];
    return new SvelteSet<string>();
  });

  const menus = $derived([...Map.groupBy(controls, (c) => c.menu)]);
  const key = (menu: string) => `${scope}/${menu}`;

  function isOpen(menu: string, list: T[]) {
    if (!remember) return !closed.has(menu);
    return (
      openGroups.get(key(menu)) ??
      (controls.length <= 30 || list.some((c) => c.main) || !!openIf?.(list))
    );
  }
  function setOpen(menu: string, open: boolean) {
    if (remember) openGroups.set(key(menu), open);
    else if (open) closed.delete(menu);
    else closed.add(menu);
  }
  const setAll = (open: boolean) => menus.forEach(([menu]) => setOpen(menu, open));
</script>

<div class="tools">
  <button type="button" onclick={() => setAll(false)}>Collapse all</button>
  <button type="button" onclick={() => setAll(true)}>Expand all</button>
</div>

{#snippet cards()}
  {#each menus as [menu, list] (menu)}
    <details
      class="card group"
      open={isOpen(menu, list)}
      ontoggle={(e) => {
        // Also a menu that opened by itself is remembered, so it stays open under your cursor
        // when the reason goes away, as when you clear its last step in a preset.
        const { open, isConnected } = e.currentTarget;
        if (!isConnected) return; // the event comes a moment later, and you've left the page
        if (open || isOpen(menu, list)) setOpen(menu, open);
      }}
    >
      <summary>
        <span>{menu}</span>{@render note?.(list)}<span class="count">{list.length}</span>
      </summary>
      {@render children(list, menu)}
    </details>
  {/each}
{/snippet}

{#if columns}<div class="columns">{@render cards()}</div>{:else}{@render cards()}{/if}
