<script lang="ts">
  import Table from './table.svelte';
</script>

<p>
  Toggle names are worked out from the avatar's settings, so some may look odd or be missing. Fix
  them on <b>Edit toggles</b>: pick a menu on the left, a toggle in the middle, then change it on
  the right.
</p>
<Table>
  <tr><td><b>Name you say</b></td><td>What you see and say</td></tr>
  <tr>
    <td><b>Voice can use it</b></td><td>Switch it off and it's also hidden from Now wearing</td>
  </tr>
  <tr><td>Other words</td><td>Extra things you can say, separated by commas</td></tr>
  <tr>
    <td><b>All avatars</b></td><td>
      Makes the row global: its name, other words, voice setting and removal apply on every avatar
      with the same parameter, or a toggle with the same name. Added controls appear there too
    </td>
  </tr>
  <tr>
    <td>Type and value</td><td>
      Bool (on/off), Int (whole number) or Float (slider), and what it is right now. Display only.
      Shown while you wear the avatar
    </td>
  </tr>
  <tr>
    <td>Drag a toggle up or down</td><td>
      Changes its place within its menu, here and on Now wearing. Press Save to keep it
    </td>
  </tr>
  <tr>
    <td><b>Test</b></td><td>
      Switches it in game so you can see what it is. Press again to switch back
    </td>
  </tr>
  <tr>
    <td><b>Remove</b></td><td>
      Takes it off the list. An avatar's own toggle waits under <b>Removed</b> if you want it back. One
      you added is deleted for good, after asking
    </td>
  </tr>
  <tr>
    <td><b>+ Add control</b></td><td>Adds a missing one: pick what it controls and name it</td>
  </tr>
  <tr>
    <td><b>Choose what it controls</b></td><td>
      Pick a menu on the left, or search. Only things that aren't already a toggle are listed
    </td>
  </tr>
  <tr>
    <td><b>+ Add another</b></td><td>
      Makes one toggle change several things. They all get the same value, so on/off goes with
      on/off and sliders with sliders. For different values, use a preset
    </td>
  </tr>
  <tr>
    <td><b>Pick it in game</b></td><td>
      Wear the avatar, press it, then flip the toggle in your VRChat menu. If several things change
      at once, click the one you meant
    </td>
  </tr>
  <tr>
    <td><b>Reset names</b></td><td>
      Undoes your renames and removals. Added controls, All avatars rows and presets stay
    </td>
  </tr>
  <tr>
    <td><b>Rename menu</b></td><td>
      Above a menu's toggles. Applies straight away, on every avatar with that menu. Empty it to get
      the original name back
    </td>
  </tr>
</Table>
<p>
  A toggle only called something like “Toggle” takes its menu's name, and toggles that would share a
  name get their menu in front. A name you type also carries over to the same toggle on your other
  avatars.
</p>
<p class="note">
  Press <b>Save</b> before closing the app. Nothing on Edit toggles or Presets is kept until you do. Save
  is grey when there's nothing to save.
</p>
