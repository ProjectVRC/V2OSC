<script lang="ts">
  import Chip from './chip.svelte';
  import Say from './say.svelte';
  import Table from './table.svelte';

  let { wake }: { wake: string } = $props();
</script>

<div class="anatomy">
  <Chip text={wake} label="wake word" kind="a" /><Chip text="glasses" label="name" kind="b" /><Chip
    text="on"
    label="what to do"
    kind="c"
  />
</div>
<Table>
  <tr><td><Say {wake} words="glasses on" /></td><td>Turns it on</td></tr>
  <tr><td><Say {wake} words="glasses off" /></td><td>Turns it off</td></tr>
  <tr><td><Say {wake} words="glasses" /></td><td>Flips it</td></tr>
  <tr>
    <td><Say {wake} words="muscle tone fifty" /></td><td>
      Sets a slider, from zero to one hundred
    </td>
  </tr>
  <tr>
    <td><Say {wake} words="set muscle tone to fifty percent" /></td><td>
      The same, said the long way
    </td>
  </tr>
  <tr>
    <td><Say {wake} words="muscle tone off" /> / <Say {wake} words="muscle tone max" /></td><td>
      Slider to 0% or 100%
    </td>
  </tr>
  <tr>
    <td><Say {wake} words="top dress on" /></td><td>
      Menu name first, when two toggles share a name
    </td>
  </tr>
  <tr><td><Say {wake} words="beach day" /></td><td>Runs a preset with that phrase</td></tr>
  <tr>
    <td><Say {wake} words="undo" /></td><td>
      Takes back your last command. Repeat to go further back (up to 20)
    </td>
  </tr>
</Table>
<p>The names are the ones shown in the app. Say the whole sentence in one go, at a normal pace.</p>
<p class="muted">
  Undo works for toggles, sliders, presets and an avatar switch you asked V2OSC for. Anything else
  that changes in the half second after a command is put back too, such as things the avatar
  switched by itself. Later changes in VRChat's own menu aren't covered, and it can't restore a
  value the app never knew.
</p>
