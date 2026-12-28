<script lang="ts">
  import GroupSwitch from '#lib/components/game/GroupSwitch.svelte';
  import EmptyPage from '#lib/components/EmptyPage.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Setting from '#lib/components/Setting.svelte';
  import Switch from '#lib/components/Switch.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { answer, GroupVoice } from '#lib/state/game-state.svelte.js';
  import { messageOf } from '#lib/utils/error.js';
  import { onDestroy, tick } from 'svelte';
  import { Announcements } from './announcements.svelte.js';
  import { chatEditor } from './chat-editor.svelte.js';
  import ChatMessage from './chat-message.svelte';

  let list = $state<HTMLElement>();

  const loading = chatEditor.open().then(({ groups, announce }) => ({
    voice: groups.filter((group) => group.key === 'chat').map((group) => new GroupVoice(group)),
    told: new Announcements(announce),
  }));
  onDestroy(() => chatEditor.flush());

  async function add() {
    chatEditor.add();
    await tick();
    [...(list?.querySelectorAll('textarea') ?? [])].at(-1)?.focus();
  }

  async function keep(saving: Promise<string>) {
    const problem = await saving;
    if (problem) chatEditor.note = problem;
  }
</script>

{#await loading then { voice, told }}
  <PageHeader
    title="Chatbox"
    subtitle="Save messages, then say “{appState.settings
      .wake}, say …”. People near you can see them."
  >
    {#snippet actions()}<span class="muted">{chatEditor.status}</span>{/snippet}
  </PageHeader>
  <div class="warn" id="gamenote">{chatEditor.note}</div>
  <div class="card narrow">
    {#each voice as group (group.key)}
      <Setting name="Voice commands">
        <GroupSwitch voice={group} title="Voice commands for the chatbox" />
      </Setting>
    {/each}
    <Setting name="Notification sound" note="The ping others hear when a message appears">
      <Switch
        checked={chatEditor.sound}
        onchange={(on) => chatEditor.setSound(on)}
        title="Notification sound"
      />
    </Setting>
  </div>
  <div class="card narrow">
    <div bind:this={list}>
      {#each chatEditor.rows as row (row)}
        <ChatMessage {row} />
      {:else}
        <p class="muted">No messages yet.</p>
      {/each}
    </div>
    <div class="buttons">
      <button type="button" onclick={add}>+ Add message</button>
      <button
        type="button"
        onclick={async () =>
          (chatEditor.note = await answer(appState.api.gamePress('clear chatbox')))}
      >
        Clear chatbox
      </button>
    </div>
  </div>
  <p class="muted narrow">
    Leave “what you say” empty to say the message itself. “Clear chatbox” removes what's showing.
  </p>
  <h2 class="part-head narrow">Announcements</h2>
  <div class="card narrow" id="announce">
    <Setting
      name="Announce commands"
      note="When a voice command works, the chatbox says what V2OSC did. People near you can see it, including the names of your toggles."
    >
      <Switch
        checked={told.on}
        onchange={(on) => keep(told.save({ on }))}
        title="Announce commands"
      />
    </Setting>
    <Setting name="Nickname" note="Who did it. Empty uses your wake word.">
      <input
        id="nickname"
        bind:value={told.nickname}
        maxlength={30}
        placeholder="nickname"
        aria-label="Nickname"
        onchange={(e) => keep(told.save({ nickname: e.currentTarget.value }))}
      />
    </Setting>
    <Setting name="Hide names" note="Doesn't say which toggle, preset or avatar it was.">
      <Switch
        checked={told.hide}
        onchange={(hide) => keep(told.save({ hide }))}
        title="Hide names"
      />
    </Setting>
    <Setting name="Looks like"><div class="bubble">{told.preview}</div></Setting>
  </div>
{:catch error}
  <EmptyPage title="Chatbox" text={messageOf(error)} />
{/await}
