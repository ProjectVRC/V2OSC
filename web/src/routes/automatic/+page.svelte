<script lang="ts">
  import LiveLine from '#lib/components/game/LiveLine.svelte';
  import EmptyPage from '#lib/components/EmptyPage.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Setting from '#lib/components/Setting.svelte';
  import { openGamePage } from '#lib/state/game-state.svelte.js';
  import { messageOf } from '#lib/utils/error.js';
  import { AutoPreset } from './auto-preset.svelte.js';

  const loading = openGamePage().then((page) => ({
    none: !page.presets.length,
    rules: page.auto.map((rule) => new AutoPreset(rule, page)),
  }));
</script>

{#snippet choice(options: AutoPreset['startOptions'], value: string, choose: (to: string) => void)}
  <select {value} onchange={(e) => choose(e.currentTarget.value)}>
    {#each options as [option, text], i (i)}
      <option value={option}>{text}</option>
    {/each}
  </select>
{/snippet}

{#await loading then { none, rules }}
  <PageHeader
    title="Automatic"
    subtitle="Run a preset by itself when you go AFK, sit down or mute."
  />
  {#if none}<p class="warn">Make a preset on the Presets page first.</p>{/if}
  <div class="narrow">
    {#each rules as rule (rule.key)}
      <div class="card">
        <Setting name={rule.starts}>
          {@render choice(rule.startOptions, rule.start, (to) => rule.chooseStart(to))}
        </Setting>
        <Setting name={rule.ends}>
          {@render choice(rule.endOptions, rule.ending, (to) => rule.chooseEnd(to))}
        </Setting>
        <LiveLine about={rule.key} />
        <div class="warn">{rule.problem}</div>
      </div>
    {/each}
  </div>
  <p class="muted narrow">
    A preset runs only if the avatar you're wearing has it. “Put things back” restores what the
    first preset changed, unless you've changed it since. Pause only stops listening, not these.
  </p>
{:catch error}
  <EmptyPage title="Automatic" text={messageOf(error)} />
{/await}
