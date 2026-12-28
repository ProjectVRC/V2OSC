<script lang="ts">
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Setting from '#lib/components/Setting.svelte';
  import Slider from '#lib/components/Slider.svelte';
  import Switch from '#lib/components/Switch.svelte';
  import { SOUNDS } from '#lib/constants/sounds.js';
  import type { SoundName } from '#lib/types/index.js';
  import { appState } from '#lib/state/app-state.svelte.js';
  import { logged } from '#lib/utils/error.js';
  import DeviceSelect from './device-select.svelte';
  import Row from './row.svelte';

  let devices = $state.raw<{ microphones: string[]; speakers: string[] } | null>(null);

  const settings = $derived(appState.settings);
  const status = $derived(appState.current.status);
  const stt = $derived(appState.providers?.stt);
  const tts = $derived(appState.providers?.tts);

  // Snapshots come all the time. Only these are a reason to look for devices again.
  const reason = $derived(
    JSON.stringify([settings.mode, appState.current.defaults, status.whisper])
  );
  $effect(() => {
    void reason;
    let old = false;
    // Without the list you can still choose the default.
    const list = (asked: Promise<string[]>) => logged(asked).then((found) => found ?? []);
    void Promise.all([list(appState.api.microphones()), list(appState.api.speakers())]).then(
      ([microphones, speakers]) => {
        if (!old) devices = { microphones, speakers };
      }
    );
    return () => {
      old = true;
    };
  });

  async function setWait(box: HTMLInputElement) {
    const seconds = Math.round(Number(box.value));
    // An empty box keeps the old number rather than becoming one second.
    if (box.value && seconds) {
      await appState.setSetting('wait', Math.min(30, Math.max(1, seconds)));
    }
    // The setting may be what it was, and then nothing else puts it back in the box.
    box.value = String(settings.wait);
  }

  const play = (name: SoundName) => logged(appState.api.playSound(name));
  async function setVolume(value: number) {
    if (await appState.setSetting('volume', value)) void play('done');
  }
</script>

{#snippet tick(
  key: 'remote' | 'feedback' | 'forever' | 'stay_commands' | 'retryRemote',
  text: string
)}
  <label class="check">
    <input
      type="checkbox"
      id={key}
      checked={settings[key]}
      onchange={async ({ currentTarget: box }) => {
        await appState.setSetting(key, box.checked);
        box.checked = settings[key]; // nothing else puts it back when that failed
      }}
    />{text}
  </label>
{/snippet}

{#if devices}
  <PageHeader
    title="Audio"
    subtitle="Resume listens until you pause. V2OSC remembers your choice when you close it."
  />
  <div class="card narrow">
    <span class="muted">
      Record uses {stt || 'local Vosk'}. Continuous listening uses offline Vosk by default.
    </span>
    {#if stt}
      <Row name="Send every detected utterance to {stt}">{@render tick('remote', 'Enable')}</Row>
    {/if}
    {#if tts}
      <Row name="Send confirmation text to {tts}">
        {@render tick('feedback', 'Kokoro Heart')}
      </Row>
    {/if}
  </div>

  <div class="card narrow">
    <Row name="Wake word">
      <input
        value={settings.wake}
        onchange={(e) => appState.setSetting('wake', e.currentTarget.value)}
      />
    </Row>
    <Row name="When to listen">
      <select
        id="mode"
        value={settings.mode}
        onchange={(e) =>
          appState.setSetting('mode', e.currentTarget.value === 'stay' ? 'stay' : 'each')}
      >
        <option value="each">Wake word before each command</option>
        <option value="stay">Stay awake after the wake word</option>
      </select>
    </Row>
    {#if settings.mode === 'stay'}
      <Row name="Seconds to stay awake (up to 30)">
        <div class="inline">
          {@render tick('forever', 'No time limit')}
          <input
            type="number"
            id="wait"
            min="1"
            max="30"
            step="1"
            value={settings.wait}
            disabled={settings.forever}
            onchange={(e) => setWait(e.currentTarget)}
          />
        </div>
      </Row>
    {/if}
    <Row name="“Stay awake” and “stay awake off” by voice">
      {@render tick('stay_commands', 'Allow')}
    </Row>
    <Row name="Microphone">
      <DeviceSelect key="mic" found={devices.microphones} current={appState.current.defaults[0]} />
    </Row>
    {#if stt && settings.whisper}
      <Row name="Send retries to {stt} instead of local Whisper">
        {@render tick('retryRemote', 'Enable')}
      </Row>
    {/if}
    <Setting
      name="Second try with Whisper"
      note="Retry unclear commands after the wake word with Whisper Base English on this PC."
    >
      <Switch
        checked={settings.whisper}
        title="Second try with Whisper"
        onchange={(on) => appState.setSetting('whisper', on)}
      />
    </Setting>
  </div>
  <div class="warn narrow" id="whisper-problem">{status.whisper}</div>

  <div class="card narrow">
    <Row name="Sound output">
      <DeviceSelect key="speaker" found={devices.speakers} current={appState.current.defaults[1]} />
    </Row>
    <Row name="Volume">
      <div class="volume">
        <Slider id="volume" step="5" value={settings.volume} onchange={setVolume} />
      </div>
    </Row>
    {#each SOUNDS as { key, name, note } (key)}
      <Setting {name} {note}>
        <button type="button" title="Hear it" onclick={() => play(key)}> Play </button>
        <Switch
          checked={settings[`sound_${key}`]}
          title={name}
          onchange={(on) => appState.setSetting(`sound_${key}`, on)}
        />
      </Setting>
    {/each}
  </div>
  <div class="warn narrow" id="sound-problem">{status.sound}</div>
  <p class="muted narrow">
    Say “glasses on”, “glasses off” or just “glasses” to flip. Sliders take a number: “muscle tone
    fifty”, “muscle tone fifty percent” or “set muscle tone to fifty”. “Undo” takes back your last
    command.
  </p>
{/if}
