<script lang="ts">
  import Toggle from './toggle.svelte';
</script>

<p>
  V2OSC lets you switch your VRChat toggles and avatars by talking. Continuous listening uses local
  Vosk by default. Check Audio for remote speech settings.
</p>
<div class="flow">
  <div><b>You speak</b><small>into your microphone</small></div>
  <i>→</i>
  <div><b>V2OSC</b><small>matches the words</small></div>
  <i>→</i>
  <div><b>VRChat</b><small>gets the change over OSC</small></div>
</div>
<ol>
  <li>In VRChat, open the Action Menu and go to <b>Options → OSC → Enabled</b>.</li>
  <li>
    Open V2OSC and wait until the bottom left says <span class="pill">
      <span class="dot ok"></span>VRChat connected · listening
    </span>
  </li>
  <li>
    Wear an avatar. Its toggles appear on <b>Now wearing</b>, grouped by menu. Click a menu to open
    or close it, use <b>Expand all</b> and <b>Collapse all</b>, or search by name.
  </li>
  <li>Say a command, or click a toggle: <Toggle name="Glasses" on /> <Toggle name="Heels" /></li>
</ol>
<p class="muted">
  Closing the window stops V2OSC. There's no confirmation sound: watch your avatar, or check <b>
    Activity
  </b>.
</p>
