<script lang="ts">
  import GroupSwitch from '#lib/components/game/GroupSwitch.svelte';
  import LiveLine from '#lib/components/game/LiveLine.svelte';
  import EmptyPage from '#lib/components/EmptyPage.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { answer, GroupVoice, inOrder, openGamePage } from '#lib/state/game-state.svelte.js';
  import type { GroupKey } from '#lib/types/index.js';
  import { logged, messageOf } from '#lib/utils/error.js';
  import NumberBox from './number-box.svelte';

  const NOTES: Partial<Record<GroupKey, string>> = {
    camera:
      "Open the camera in VRChat first: apps aren't allowed to. You can also say “zoom fifty” (20 to 100) or “zoom max”. Undo puts a setting back.",
    size: "Say “size one and a half meters”. It's your eye height. Some worlds don't allow changing it.",
    mute: "Needs Toggle Voice on in VRChat. When you're unmuted, others hear you say the command.",
    safe: "Turns on VRChat's Safe Mode, which hides other people's avatars and effects. Turn it off from VRChat's menu.",
    moves: 'Off until you switch it on. Turning works in VR with Comfort Turning on.',
  };

  let note = $state('');

  // The chatbox has a page of its own.
  const loading = openGamePage().then(({ groups, height }) => ({
    height,
    groups: groups
      .filter((group) => group.key !== 'chat')
      .map((group) => ({ ...group, voice: new GroupVoice(group) })),
  }));

  async function report(sent: Promise<string>) {
    note = await answer(sent);
    await logged(appState.refresh());
  }
</script>

{#await loading then { groups, height }}
  <PageHeader
    title="VRChat"
    subtitle="Say “{appState.settings
      .wake}, …” with any of these, or click. Switch Voice off for what you don't want heard."
  />
  <div class="warn" id="gamenote">{note}</div>
  <div class="columns">
    {#each groups as group (group.key)}
      <div class="card">
        <div class="set">
          <b>{group.title}</b>
          <label class="voice">
            <span class="muted">Voice</span>
            <GroupSwitch voice={group.voice} title="Voice commands for {group.title}" />
          </label>
        </div>
        <div class="muted">{NOTES[group.key]}</div>
        {#if group.key === 'size'}<LiveLine about="height" />{/if}
        {#if group.key === 'mute'}<LiveLine about="mute" />{/if}
        <div class="chips">
          {#each group.commands as { say, taken } (say)}
            <button
              type="button"
              class={{ taken }}
              title={taken
                ? 'One of your toggles or presets already uses these words, so saying them does that instead'
                : undefined}
              onclick={() => report(appState.api.gamePress(say))}
            >
              {say}
            </button>
          {/each}
        </div>
        {#if group.key === 'camera'}
          <NumberBox
            label="Set zoom"
            min={20}
            max={150}
            placeholder="20 to 150"
            send={(value) => {
              if (value !== null) void report(appState.api.setZoom(value));
            }}
          />
        {:else if group.key === 'size'}
          <div class="default-height">
            <b>Default height</b>
            <div class="muted">
              “Reset size” brings you back to this. Leave it empty to go back to the height you had
              before.
            </div>
            <NumberBox
              label="Save default"
              id="height"
              min={0.1}
              max={100}
              step={0.01}
              placeholder="meters, e.g. 1.65"
              title="Default height in meters"
              value={height ?? ''}
              emptyToo
              send={(value) => report(inOrder(() => appState.api.saveHeight(value)))}
            />
          </div>
        {/if}
      </div>
    {/each}
  </div>
{:catch error}
  <EmptyPage title="VRChat" text={messageOf(error)} />
{/await}
