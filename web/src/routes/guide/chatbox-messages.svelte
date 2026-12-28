<script lang="ts">
  import Say from './say.svelte';
  import Table from './table.svelte';

  let { wake }: { wake: string } = $props();
</script>

<ol>
  <li>Open <b>Chatbox</b> and press <b>+ Add message</b>.</li>
  <li>Type what should appear, up to 144 characters.</li>
  <li>
    Type a short <b>what you say</b>, such as “goodbye”, or leave it empty to say the whole message.
    Use real words: the recognizer can't hear abbreviations like “brb”.
  </li>
</ol>
<Table>
  <tr>
    <td><Say {wake} words="say be right back" /></td><td>Shows that message above your head</td>
  </tr>
  <tr><td><Say {wake} words="clear chatbox" /></td><td>Removes it</td></tr>
</Table>
<p class="muted">
  Only saved messages can be said, so V2OSC never posts what it thinks it heard. Leave a second or
  two between messages, or VRChat may mute your chatbox.
</p>
<h3>Announce commands</h3>
<p>
  Off until you switch it on. When a voice command works, people near you see what it did, such as
  “🤖 {wake} &gt;&gt; Glasses on”. The robot shows it wasn't typed by you.
</p>
<Table>
  <tr><td><b>Nickname</b></td><td>The name in front. Empty uses your wake word</td></tr>
  <tr>
    <td><b>Hide names</b></td><td>
      Says “Consider it done.” instead of naming your toggles, presets and avatars
    </td>
  </tr>
</Table>
<p class="muted">
  Clicks, automatic presets, chatbox commands and panic aren't announced. Several quick commands
  show only the newest. A message you send yourself is left up for at least 10 seconds.
</p>
