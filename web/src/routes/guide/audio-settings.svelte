<script lang="ts">
  import Table from './table.svelte';

  let { wake }: { wake: string } = $props();
</script>

<Table>
  <tr>
    <td><b>Wake word</b></td><td>
      Currently <b>{wake}</b>. Pick something you won't say by accident
    </td>
  </tr>
  <tr>
    <td><b>When to listen</b></td><td>
      Wake word before every command, or stay awake after it for as many seconds as you set, up to
      30. Say “stop listening” to end that early. <b>No time limit</b> keeps it listening until you do,
      or press Pause
    </td>
  </tr>
  <tr>
    <td><b>Stay awake by voice</b></td><td>
      Say “{wake}, stay awake” or “{wake}, stay awake off” to switch the mode
    </td>
  </tr>
  <tr><td><b>Microphone</b></td><td>Which mic to use</td></tr>
  <tr>
    <td><b>Sound output</b> and <b>Volume</b></td><td>Where the sounds play, and how loud</td>
  </tr>
  <tr>
    <td><b>Sounds</b></td><td>Each is off until you switch it on. <b>Play</b> lets you hear it</td>
  </tr>
  <tr><td><b>Pause</b> (bottom left)</td><td>Ignores your voice until you press Resume</td></tr>
</Table>
<h3>Second try with Whisper</h3>
<p>
  When enabled, unclear commands after your wake word get a second pass with Whisper on this PC.
  Only the optional remote retry switch sends these clips to a service. Activity marks these
  commands <b>(second try)</b>.
</p>
<p>
  Record uses the configured transcription service if available. Enabling remote continuous
  listening sends every detected utterance, including background conversations. Spoken confirmations
  send command text to the configured speech service.
</p>
<h3>When each sound plays</h3>
<Table>
  <tr>
    <td><b>Wake word heard</b></td><td>
      You said just the wake word and it's listening. Stay awake only
    </td>
  </tr>
  <tr>
    <td><b>Stopped listening</b></td><td>
      The wait ran out, or you said “stop listening”. Stay awake only
    </td>
  </tr>
  <tr><td><b>Command done</b></td><td>The command was carried out</td></tr>
  <tr>
    <td><b>Command not done</b></td><td>It heard your wake word but couldn't do what followed</td>
  </tr>
  <tr>
    <td><b>Something's wrong</b></td><td>The microphone is lost, or VRChat can't be found</td>
  </tr>
</Table>
<p>
  Changes apply straight away. <b>Themes</b> in the sidebar changes the colours and the size of text and
  buttons.
</p>
