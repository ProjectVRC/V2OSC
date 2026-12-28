<script lang="ts">
  import Modal from '#lib/components/Modal.svelte';
  import { PERMISSIONS } from '#lib/constants/permissions.js';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { picturesState } from '#lib/state/pictures-state.svelte.js';
  import { messageOf } from '#lib/utils/error.js';
  import { onMount } from 'svelte';

  let { onclose }: { onclose: () => void } = $props();

  /** What was found of VRCX. Null until then, and the dialog waits for it. */
  let vrcx = $state<string | null>(null);
  let never = $state(false);
  // Only a start: what you tick is yours until you continue.
  const allowed = $state({
    fix_files: appState.settings.fix_files,
    use_vrcx: appState.settings.use_vrcx,
  });

  onMount(async () => {
    try {
      const status = await appState.api.vrcxStatus();
      vrcx = status.problem || status.text;
    } catch (error) {
      vrcx = messageOf(error);
    }
  });

  // However it was closed, also with Escape. One that can't be saved doesn't stop the rest.
  async function save() {
    for (const { key } of PERMISSIONS) await appState.setSetting(key, allowed[key]);
    if (never) await appState.setSetting('skip_welcome', true);
    picturesState.clear();
    onclose();
  }
</script>

{#if vrcx !== null}
  <Modal id="welcome" onclose={save}>
    {#snippet children(close)}
      <h1>Before you start</h1>
      <p>This is the Rust edition of V2OSC. It communicates with VRChat through OSC.</p>
      <p>
        The microphone stays paused until you press Resume. Record uses the displayed transcription
        service when configured. Check Audio for remote listening, retries and spoken confirmations.
      </p>
      <p>
        It's been tested, but AI gets things wrong and there are no guarantees. Use it at your own
        risk.
      </p>
      <p>Found a problem or have a question? Message projectvr on Discord.</p>
      <p><b>Allow V2OSC to:</b></p>
      {#each PERMISSIONS as { key, name, note } (key)}
        <label class="allow">
          <input type="checkbox" id="allow-{key}" bind:checked={allowed[key]} />
          <span>
            <div>{name}</div>
            <div class="muted">{key === 'use_vrcx' ? `${note} ${vrcx}` : note}</div>
          </span>
        </label>
      {/each}
      <p>Both are optional, and you can change them later on the Permissions page.</p>
      <div class="set">
        <label>
          <input type="checkbox" id="never" bind:checked={never} /> Don't show this again
        </label>
        <!-- svelte-ignore a11y_autofocus -->
        <button type="button" class="main" autofocus onclick={close}>Continue</button>
      </div>
    {/snippet}
  </Modal>
{/if}
