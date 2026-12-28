<script lang="ts">
  import Table from './table.svelte';
  import Tile from './tile.svelte';
</script>

<p>A preset changes several things with one phrase, such as a whole outfit.</p>
<div class="steps">
  <Tile name="Fur Coat" pick="on" /><Tile name="Dress" pick="off" /><Tile name="Glasses" />
</div>
<p>
  <b>No change</b> leaves that item as it is. Sliders and number settings take a number, or stay blank.
</p>
<ol>
  <li>Open <b>Presets</b> and pick the avatar at the top.</li>
  <li>Press <b>+ New preset</b>, or <b>+ From what I'm wearing</b> to copy your current look.</li>
  <li>
    Type the phrase you want to say on the right, then choose On or Off for each item in the middle.
  </li>
  <li>Press <b>Try</b> to see it, then <b>Save</b>.</li>
</ol>
<Table>
  <tr><td>Click a preset in the list</td><td>Opens it for editing</td></tr>
  <tr><td>Drag a preset up or down</td><td>Changes the order. Press Save to keep it</td></tr>
  <tr><td><b>Duplicate</b></td><td>Makes a copy to change. Give it its own phrase</td></tr>
  <tr><td><b>Try</b></td><td>Applies it now. You need to be wearing that avatar</td></tr>
  <tr>
    <td><b>Use on every avatar</b></td><td>
      Makes it global. It changes the same parameter, or a toggle with the same name, and skips what
      an avatar doesn't have. An avatar's own preset with the same phrase wins
    </td>
  </tr>
  <tr><td><b>Delete</b></td><td>Removes the open preset</td></tr>
</Table>
<p class="muted">
  A phrase that matches a toggle's name, “undo” or an avatar command is skipped. Saving warns you.
</p>
