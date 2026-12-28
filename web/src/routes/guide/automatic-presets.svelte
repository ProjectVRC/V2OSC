<script lang="ts">
  import Table from './table.svelte';
</script>

<p>
  On <b>Automatic</b>, pick a preset to run when you go AFK, sit down or mute, and what happens when
  that ends.
</p>
<Table>
  <tr><td><b>Nothing</b></td><td>Leaves things as they are</td></tr>
  <tr>
    <td><b>Put things back</b></td><td>
      Restores what the first preset changed, unless you've changed it since
    </td>
  </tr>
  <tr><td>A preset</td><td>Runs that preset instead</td></tr>
</Table>
<p class="muted">
  Make the preset first on <b>Presets</b>. For all your avatars, switch on
  <b>Use on every avatar</b>. These run even while voice is paused.
</p>
