<script lang="ts">
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Setting from '#lib/components/Setting.svelte';
  import Switch from '#lib/components/Switch.svelte';
  import { PERMISSIONS } from '#lib/constants/permissions.js';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { libraryState } from '#lib/state/library-state.svelte.js';
  import { picturesState } from '#lib/state/pictures-state.svelte.js';
  import type { VrcxStatus } from '#lib/types/index.js';
  import { logged, messageOf } from '#lib/utils/error.js';
  import { untrack } from 'svelte';
  import SetupCard from './setup-card.svelte';

  let vrcx = $state.raw<VrcxStatus | null>(null);
  let problem = $state('');

  const settings = $derived(appState.settings);
  const vrcxd = $derived(appState.providers?.vrcxd);
  const vrcxText = $derived.by(() => {
    if (!vrcx) return '';
    if (!settings.use_vrcx || vrcx.path) return vrcx.text;
    return vrcx.problem ? '' : 'No database found. Choose it here.';
  });

  let asked = 0;
  async function load() {
    const mine = ++asked;
    try {
      const [status, note] = await Promise.all([
        appState.api.vrcxStatus(),
        appState.api.vrcxdNote(),
      ]);
      if (mine !== asked) return; // a newer answer is on its way
      vrcx = status;
      libraryState.vrcxdNote = note;
    } catch (error) {
      problem = messageOf(error);
      vrcx ??= { path: null, installed: false, problem: '', chosen: false, text: '' };
    }
  }
  // Now, and again whenever VRCX's database has been read.
  const reads = $derived(appState.current.vrcxReads);
  $effect(() => {
    void reads;
    void untrack(load);
  });

  async function allow(key: (typeof PERMISSIONS)[number]['key'], on: boolean) {
    problem = '';
    await appState.setSetting(key, on);
    if (key === 'use_vrcx') picturesState.clear();
    await load();
  }

  async function allowVrcxd(on: boolean) {
    problem = '';
    await appState.setSetting('use_vrcxd', on);
    await (on ? logged(libraryState.readVrcxd()) : load());
  }

  async function chooseVrcx(forget: boolean) {
    const message = await appState.api.chooseVrcx(forget).catch(messageOf);
    if (message === null) return;
    problem = message;
    if (message) return;
    picturesState.clear();
    await load();
  }

  async function importPython() {
    try {
      const found = await appState.api.choosePython();
      if (!found) return;
      const question = `Import ${found.setups} avatar setups and settings from ${found.importedFrom}? This replaces the Rust profile after saving a backup. Unsaved edits will be lost.`;
      if (!window.confirm(question)) return;
      await appState.api.importPython();
      // Every page still shows the old profile, so start afresh.
      location.reload();
    } catch (error) {
      problem = messageOf(error);
    }
  }
</script>

{#if vrcx}
  <PageHeader
    title="Permissions"
    subtitle="What V2OSC may touch outside its own folder. Changes apply straight away."
  />
  <div class="card narrow">
    <b>Python settings</b>
    <p class="muted">
      {appState.current.importedFrom
        ? `Imported from ${appState.current.importedFrom}`
        : 'Choose the folder containing settings.json and avatars. The original files stay untouched.'}
    </p>
    <button type="button" onclick={importPython}>Import Python settings…</button>
  </div>
  <SetupCard />
  <div class="card narrow">
    {#each PERMISSIONS as { key, name, note } (key)}
      <Setting {name} {note}>
        <Switch checked={settings[key]} title={name} onchange={(on) => allow(key, on)} />
      </Setting>
    {/each}
  </div>
  <div class="card narrow">
    <div class="set">
      <div class="grow">
        <div>VRCX location</div>
        <div class="warn">{vrcx.problem}</div>
        <div class="muted">{vrcxText}</div>
      </div>
      <button type="button" disabled={!settings.use_vrcx} onclick={() => chooseVrcx(false)}>
        Choose file…
      </button>
      <button
        type="button"
        disabled={!settings.use_vrcx || !vrcx.chosen}
        onclick={() => chooseVrcx(true)}
      >
        Find automatically
      </button>
    </div>
  </div>
  {#if vrcxd?.origin || vrcxd?.problem}
    <div class="card narrow">
      <div class="set">
        <div class="grow">
          <div>Use VRCXD for avatar authors and last worn dates</div>
          <div class="muted">
            {vrcxd.problem
              ? `Can't use it. ${vrcxd.problem}.`
              : `Reads your avatar list from ${vrcxd.origin}. Nothing there is changed.`}
          </div>
          <div class="muted" id="vrcxd-note">{libraryState.vrcxdNote}</div>
        </div>
        {#if vrcxd.origin}
          <Switch checked={settings.use_vrcxd} title="Use VRCXD" onchange={allowVrcxd} />
        {/if}
      </div>
    </div>
  {/if}
  <div class="warn">{problem}</div>
{/if}
