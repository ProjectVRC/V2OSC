<script lang="ts">
  import Say from './say.svelte';
  import Table from './table.svelte';

  let { wake }: { wake: string } = $props();
</script>

<ol>
  <li>Open <b>Avatars</b>. Each avatar you've worn with OSC on is listed.</li>
  <li>
    Type a short <b>voice name</b> in its box. Use commas for more than one. Click outside the box to
    keep it.
  </li>
  <li>Say it:</li>
</ol>
<Table>
  <tr><td><Say {wake} words="wear fox" /></td><td>Switches to the avatar named “fox”</td></tr>
  <tr><td><Say {wake} words="switch to fox" /></td><td>The same</td></tr>
  <tr><td><Say {wake} words="switch back" /></td><td>Returns to the avatar you had before</td></tr>
</Table>
<p>
  You can also press <b>Wear</b>. <b>Edit toggles</b> on a card lets you set up an avatar you aren't wearing.
</p>
<p>
  If a name is cut off, drag the line beside the left menu, or between the columns on Edit toggles
  and Presets. Double-click a line to reset it.
</p>
<p>
  The box beside the search sorts them: named first, newest or oldest upload, last updated, or name.
  Dates come from VRCX.
</p>
<p class="note">
  If VRChat ignores the switch, add that avatar to your <b>favorites</b> in game and try again.
</p>
<p class="muted">
  Pictures and upload dates come from VRCX, if you allow it on <b>Permissions</b>. An avatar VRCX
  hasn't seen shows a plain coloured box. The first time, pictures arrive one a second, so VRChat
  isn't flooded with requests.
</p>
<p class="muted">
  With your own VRCXD server set up and allowed on <b>Permissions</b>, cards also show who made an
  avatar and when you last wore it, and you can sort by both.
</p>
