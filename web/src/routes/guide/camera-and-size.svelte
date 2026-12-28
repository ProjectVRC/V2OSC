<script lang="ts">
  import Say from './say.svelte';
  import Table from './table.svelte';

  let { wake }: { wake: string } = $props();
</script>

<p>
  Some things work on any avatar. The <b>VRChat</b> page lists them all, with a button for each and
  a <b>Voice</b> switch for each kind.
</p>
<Table>
  <tr>
    <td><Say {wake} words="take a photo" /> / <Say {wake} words="timed photo" /></td><td>
      Takes a picture. Open the camera in VRChat first
    </td>
  </tr>
  <tr>
    <td><Say {wake} words="close camera" /></td><td>
      Puts the camera away. VRChat doesn't let apps open it again
    </td>
  </tr>
  <tr>
    <td><Say {wake} words="zoom in" /> / <Say {wake} words="zoom fifty" /></td><td>
      Zooms the camera. Also out, max and reset
    </td>
  </tr>
  <tr>
    <td><Say {wake} words="look at me on" /> / <Say {wake} words="green screen on" /></td><td>
      Camera options, on or off. Also hide players, smooth camera and lock camera
    </td>
  </tr>
  <tr>
    <td>
      <Say {wake} words="size one seventy eight" /> / <Say
        {wake}
        words="size one and a half meters"
      />
    </td><td>
      Sets your eye height. Also get bigger, get smaller and reset size, which goes to the default
      height you save on the page
    </td>
  </tr>
  <tr>
    <td><Say {wake} words="mute" /> / <Say {wake} words="unmute" /></td><td>
      Your VRChat microphone
    </td>
  </tr>
  <tr>
    <td><Say {wake} words="panic" /> / <Say {wake} words="safe mode" /></td><td>
      Turns on Safe Mode
    </td>
  </tr>
  <tr>
    <td>
      <Say {wake} words="jump" /> / <Say {wake} words="turn left" /> / <Say
        {wake}
        words="quick menu"
      />
    </td><td>Off until you switch them on</td>
  </tr>
</Table>
<p class="note">
  If one of your toggles or presets already uses the same words, yours wins. The VRChat page crosses
  that one out.
</p>
<p class="muted">
  Mute and unmute need <b>Toggle Voice</b> on in VRChat's microphone settings. Unmuted people hear you
  say the command. Undo puts back your size, camera settings and mute, and takes down a chatbox message.
  It can't take back a photo, a closed camera or a jump.
</p>
