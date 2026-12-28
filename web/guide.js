// The "?" guide. Plain static text; the only thing filled in is your wake word.
// The little pictures reuse the app's own styles, so they match what you see.
(() => {
  const W = `<span class="wake"></span>`;
  const say = words => `<span class="say">“${W}, ${words}”</span>`;
  const table = rows => `<table>${rows.map(([a, b]) => `<tr><td>${a}</td><td>${b}</td></tr>`).join("")}</table>`;
  const chip = (text, label, kind) => `<div class="part"><b class="${kind}">${text}</b><small>${label}</small></div>`;
  const toggle = (name, on) => `<span class="fake ${on ? "on" : ""}">${name}<span class="sw"></span></span>`;
  const tile = (name, pick) => `<div class="tile ${pick ? "changed" : ""}"><b>${name}</b><div class="seg">${
    [["No change", ""], ["On", "on"], ["Off", "off"]].map(([text, kind]) =>
      `<button tabindex="-1" class="${kind === pick ? "pick " + kind : ""}">${text}</button>`).join("")}</div></div>`;

  // What's new, for the people using the app: add the new version at the top, in plain words.
  const changes = [
    ["0.4.0 · Rust", ["Whisper Base English now runs locally for second tries. Vosk handles continuous speech boundaries and quiet commands. Remote retries are optional on Audio."]],
    ["0.3.0 · Rust", ["Import Python setups from Permissions. Improved automatic names, linked preset steps, undo and Whisper retries."]],
    ["0.2.0 · Rust", ["V2OSC now runs in Tauri. Resume starts local listening. Record uses the speech service shown above the page when configured. Audio has optional Whisper and Kokoro settings."]],
    ["2.11.0", ["Second try with Whisper (tick it on the Audio page): when your wake word is heard but the rest isn't clear, such as with someone talking over you, a second recognizer listens again."]],
    ["2.10.1", ["Announcements now start with a robot, so it's clear you didn't type them: “🤖 Computer >> Glasses on”."]],
    ["2.10.0", ["Announce commands: the chatbox can say what V2OSC did, such as “Computer: Glasses on”, with a nickname you choose. Switch it on at the bottom of the Chatbox page. “Hide names” keeps your toggle names private.",
      "The box under Avatar size is now your default height, which “reset size” brings you back to."]],
    ["2.9.2", ["On “System default”, the microphone now follows when you change the default in Windows."]],
    ["2.9.1", ["Sizes can be said the usual way: “size one seventy eight” is 1.78 m."]],
    ["2.9.0", ["Say “stay awake” or “stay awake off” after your wake word to switch that mode. You can turn these off on the Audio page.",
      "A “No time limit” box for stay awake. It then listens until you say “stop listening” or press Pause.",
      "Activity shows when it started and stopped listening."]],
    ["2.8.0", ["A “stopped listening” sound for when stay awake ends. Switch it on on the Audio page.",
      "Say “stop listening” to end stay awake early."]],
    ["2.7.0", ["Sounds for when a command is done, isn't done, or something's wrong. Switch on the ones you want on the Audio page, with their volume and output.",
      "Choose how long it stays awake after the wake word, up to 30 seconds.",
      "The Voice page is now called Audio."]],
    ["2.6.0", ["Drag toggles and presets up and down to put them in the order you like, then press Save.",
      "The Remove and Delete buttons are red.",
      "“Test” twice now puts everything on a toggle back as it was, and “Try” includes changes you haven't saved.",
      "Fixed saved “Also changes” entries being renamed when you saved from another avatar.",
      "Deleting an added control set to “All avatars” also removes a copy with the same name that you added separately on another avatar. Deletions happen when you press Save."]],
    ["2.5.0", ["One toggle can now change several things: “+ Add another” on Edit toggles.",
      "Edit toggles now says how to change a value: by saying it."]],
    ["2.4.0", ["A new way to choose what an added control changes: folders for each menu, a search box and current values.",
      "“Pick it in game”: flip the toggle in your VRChat menu and V2OSC picks it up."]],
    ["2.3.1", ["Undo now works for the camera (zoom and its on/off settings), mute and unmute, and chatbox messages.",
      "Removed “open camera”: VRChat doesn't let apps open it. Open it in game, then use the other camera commands."]],
    ["2.3.0", ["New VRChat page: take photos, work the camera, change your size, mute and unmute, and turn on Safe Mode by voice.",
      "Jump, turn and quick menu commands, off until you switch them on.",
      "New Chatbox page: save messages and say “say …” to send them.",
      "New Automatic page: run a preset when you go AFK, sit down or mute, and put things back after."]],
    ["2.2.0", ["Clearer toggle names: one only called “Toggle” now takes its menu's name, and toggles that shared a name get their menu in front.",
      "Rename a whole menu on Edit toggles. It applies on every avatar with that menu.",
      "Renaming a toggle no longer renames others that end in the same word.",
      "Your names and presets are kept when an avatar is re-uploaded with new VRCFury tags.",
      "Fixed several ways saved names and shared settings could be lost or reach the wrong toggle."]],
    ["2.1.1", ["This What's new list. Click the version number at the bottom right to open it."]],
    ["2.1.0", ["V2OSC has an installer.",
      "It asks before editing VRChat's avatar files or using VRCX. Change your answer on the Permissions page.",
      "Avatar pictures download gently, so VRChat isn't flooded with requests.",
      "Safety fixes. Pause now turns the microphone off."]],
    ["2.0.7", ["A note that the app is AI-made, shown when it opens."]],
    ["2.0.6", ["Save is greyed out until you change something."]],
    ["2.0.5", ["You can clear the Activity list."]],
    ["2.0.4", ["Drag the lines between columns to resize them."]],
    ["2.0.3", ["Sort your avatars by upload date or name.", "Choose a text and button size on the Themes page."]],
    ["2.0.2", ["The Voice page shows which microphone is the system default."]],
    ["2.0.1", ["Fixed settings and presets that could be lost when saving."]],
    ["2.0.0", ["A new design with themes, and toggles and presets that work on all your avatars."]],
  ];

  const sections = [
    ["start", "Getting started", `
      <p>V2OSC lets you switch your VRChat toggles and avatars by talking. Continuous listening uses local Vosk by default. Check Audio for remote speech settings.</p>
      <div class="flow">
        <div><b>You speak</b><small>into your microphone</small></div><i>→</i>
        <div><b>V2OSC</b><small>matches the words</small></div><i>→</i>
        <div><b>VRChat</b><small>gets the change over OSC</small></div>
      </div>
      <ol>
        <li>In VRChat, open the Action Menu and go to <b>Options → OSC → Enabled</b>.</li>
        <li>Open V2OSC and wait until the bottom left says <span class="pill"><span class="dot ok"></span>VRChat connected · listening</span></li>
        <li>Wear an avatar. Its toggles appear on <b>Now wearing</b>, grouped by menu. Click a menu to open or close it, use <b>Expand all</b> and <b>Collapse all</b>, or search by name.</li>
        <li>Say a command, or click a toggle: ${toggle("Glasses", true)} ${toggle("Heels", false)}</li>
      </ol>
      <p class="muted">Closing the window stops V2OSC. There's no confirmation sound: watch your avatar, or check <b>Activity</b>.</p>`],

    ["say", "What to say", `
      <div class="anatomy">${chip(W, "wake word", "a")}${chip("glasses", "name", "b")}${chip("on", "what to do", "c")}</div>
      ${table([
        [say("glasses on"), "Turns it on"],
        [say("glasses off"), "Turns it off"],
        [say("glasses"), "Flips it"],
        [say("muscle tone fifty"), "Sets a slider, from zero to one hundred"],
        [say("set muscle tone to fifty percent"), "The same, said the long way"],
        [say("muscle tone off") + " / " + say("muscle tone max"), "Slider to 0% or 100%"],
        [say("top dress on"), "Menu name first, when two toggles share a name"],
        [say("beach day"), "Runs a preset with that phrase"],
        [say("undo"), "Takes back your last command. Repeat to go further back (up to 20)"],
      ])}
      <p>The names are the ones shown in the app. Say the whole sentence in one go, at a normal pace.</p>
      <p class="muted">Undo works for toggles, sliders, presets and an avatar switch you asked V2OSC for. Anything else that changes in the half second after a command is put back too, such as things the avatar switched by itself. Later changes in VRChat's own menu aren't covered, and it can't restore a value the app never knew.</p>`],

    ["avatars", "Changing avatars", `
      <ol>
        <li>Open <b>Avatars</b>. Each avatar you've worn with OSC on is listed.</li>
        <li>Type a short <b>voice name</b> in its box. Use commas for more than one. Click outside the box to keep it.</li>
        <li>Say it:</li>
      </ol>
      ${table([
        [say("wear fox"), "Switches to the avatar named “fox”"],
        [say("switch to fox"), "The same"],
        [say("switch back"), "Returns to the avatar you had before"],
      ])}
      <p>You can also press <b>Wear</b>. <b>Edit toggles</b> on a card lets you set up an avatar you aren't wearing.</p>
      <p>If a name is cut off, drag the line beside the left menu, or between the columns on Edit toggles and Presets. Double-click a line to reset it.</p>
      <p>The box beside the search sorts them: named first, newest or oldest upload, last updated, or name. Dates come from VRCX.</p>
      <p class="note">If VRChat ignores the switch, add that avatar to your <b>favorites</b> in game and try again.</p>
      <p class="muted">Pictures and upload dates come from VRCX, if you allow it on <b>Permissions</b>. An avatar VRCX hasn't seen shows a plain coloured box. The first time, pictures arrive one a second, so VRChat isn't flooded with requests.</p>
      <p class="muted">With your own VRCXD server set up and allowed on <b>Permissions</b>, cards also show who made an avatar and when you last wore it, and you can sort by both.</p>`],

    ["presets", "Presets", `
      <p>A preset changes several things with one phrase, such as a whole outfit.</p>
      <div class="steps">${tile("Fur Coat", "on")}${tile("Dress", "off")}${tile("Glasses", "")}</div>
      <p><b>No change</b> leaves that item as it is. Sliders and number settings take a number, or stay blank.</p>
      <ol>
        <li>Open <b>Presets</b> and pick the avatar at the top.</li>
        <li>Press <b>+ New preset</b>, or <b>+ From what I'm wearing</b> to copy your current look.</li>
        <li>Type the phrase you want to say on the right, then choose On or Off for each item in the middle.</li>
        <li>Press <b>Try</b> to see it, then <b>Save</b>.</li>
      </ol>
      ${table([
        ["Click a preset in the list", "Opens it for editing"],
        ["Drag a preset up or down", "Changes the order. Press Save to keep it"],
        ["<b>Duplicate</b>", "Makes a copy to change. Give it its own phrase"],
        ["<b>Try</b>", "Applies it now. You need to be wearing that avatar"],
        ["<b>Use on every avatar</b>", "Makes it global. It changes the same parameter, or a toggle with the same name, and skips what an avatar doesn't have. An avatar's own preset with the same phrase wins"],
        ["<b>Delete</b>", "Removes the open preset"],
      ])}
      <p class="muted">A phrase that matches a toggle's name, “undo” or an avatar command is skipped. Saving warns you.</p>`],

    ["edit", "Editing toggles", `
      <p>Toggle names are worked out from the avatar's settings, so some may look odd or be missing. Fix them on <b>Edit toggles</b>: pick a menu on the left, a toggle in the middle, then change it on the right.</p>
      ${table([
        ["<b>Name you say</b>", "What you see and say"],
        ["<b>Voice can use it</b>", "Switch it off and it's also hidden from Now wearing"],
        ["Other words", "Extra things you can say, separated by commas"],
        ["<b>All avatars</b>", "Makes the row global: its name, other words, voice setting and removal apply on every avatar with the same parameter, or a toggle with the same name. Added controls appear there too"],
        ["Type and value", "Bool (on/off), Int (whole number) or Float (slider), and what it is right now. Display only. Shown while you wear the avatar"],
        ["Drag a toggle up or down", "Changes its place within its menu, here and on Now wearing. Press Save to keep it"],
        ["<b>Test</b>", "Switches it in game so you can see what it is. Press again to switch back"],
        ["<b>Remove</b>", "Takes it off the list. An avatar's own toggle waits under <b>Removed</b> if you want it back. One you added is deleted for good, after asking"],
        ["<b>+ Add control</b>", "Adds a missing one: pick what it controls and name it"],
        ["<b>Choose what it controls</b>", "Pick a menu on the left, or search. Only things that aren't already a toggle are listed"],
        ["<b>+ Add another</b>", "Makes one toggle change several things. They all get the same value, so on/off goes with on/off and sliders with sliders. For different values, use a preset"],
        ["<b>Pick it in game</b>", "Wear the avatar, press it, then flip the toggle in your VRChat menu. If several things change at once, click the one you meant"],
        ["<b>Reset names</b>", "Undoes your renames and removals. Added controls, All avatars rows and presets stay"],
        ["<b>Rename menu</b>", "Above a menu's toggles. Applies straight away, on every avatar with that menu. Empty it to get the original name back"],
      ])}
      <p>A toggle only called something like “Toggle” takes its menu's name, and toggles that would share a name get their menu in front. A name you type also carries over to the same toggle on your other avatars.</p>
      <p class="note">Press <b>Save</b> before closing the app. Nothing on Edit toggles or Presets is kept until you do. Save is grey when there's nothing to save.</p>`],

    ["game", "Camera, size and more", `
      <p>Some things work on any avatar. The <b>VRChat</b> page lists them all, with a button for each and a <b>Voice</b> switch for each kind.</p>
      ${table([
        [say("take a photo") + " / " + say("timed photo"), "Takes a picture. Open the camera in VRChat first"],
        [say("close camera"), "Puts the camera away. VRChat doesn't let apps open it again"],
        [say("zoom in") + " / " + say("zoom fifty"), "Zooms the camera. Also out, max and reset"],
        [say("look at me on") + " / " + say("green screen on"), "Camera options, on or off. Also hide players, smooth camera and lock camera"],
        [say("size one seventy eight") + " / " + say("size one and a half meters"), "Sets your eye height. Also get bigger, get smaller and reset size, which goes to the default height you save on the page"],
        [say("mute") + " / " + say("unmute"), "Your VRChat microphone"],
        [say("panic") + " / " + say("safe mode"), "Turns on Safe Mode"],
        [say("jump") + " / " + say("turn left") + " / " + say("quick menu"), "Off until you switch them on"],
      ])}
      <p class="note">If one of your toggles or presets already uses the same words, yours wins. The VRChat page crosses that one out.</p>
      <p class="muted">Mute and unmute need <b>Toggle Voice</b> on in VRChat's microphone settings. Unmuted people hear you say the command. Undo puts back your size, camera settings and mute, and takes down a chatbox message. It can't take back a photo, a closed camera or a jump.</p>`],

    ["chat", "Chatbox messages", `
      <ol>
        <li>Open <b>Chatbox</b> and press <b>+ Add message</b>.</li>
        <li>Type what should appear, up to 144 characters.</li>
        <li>Type a short <b>what you say</b>, such as “goodbye”, or leave it empty to say the whole message. Use real words: the recognizer can't hear abbreviations like “brb”.</li>
      </ol>
      ${table([
        [say("say be right back"), "Shows that message above your head"],
        [say("clear chatbox"), "Removes it"],
      ])}
      <p class="muted">Only saved messages can be said, so V2OSC never posts what it thinks it heard. Leave a second or two between messages, or VRChat may mute your chatbox.</p>
      <h3>Announce commands</h3>
      <p>Off until you switch it on. When a voice command works, people near you see what it did, such as “🤖 <span class="wake"></span> >> Glasses on”. The robot shows it wasn't typed by you.</p>
      ${table([
        ["<b>Nickname</b>", "The name in front. Empty uses your wake word"],
        ["<b>Hide names</b>", "Says “Consider it done.” instead of naming your toggles, presets and avatars"],
      ])}
      <p class="muted">Clicks, automatic presets, chatbox commands and panic aren't announced. Several quick commands show only the newest. A message you send yourself is left up for at least 10 seconds.</p>`],

    ["auto", "Automatic presets", `
      <p>On <b>Automatic</b>, pick a preset to run when you go AFK, sit down or mute, and what happens when that ends.</p>
      ${table([
        ["<b>Nothing</b>", "Leaves things as they are"],
        ["<b>Put things back</b>", "Restores what the first preset changed, unless you've changed it since"],
        ["A preset", "Runs that preset instead"],
      ])}
      <p class="muted">Make the preset first on <b>Presets</b>. For all your avatars, switch on <b>Use on every avatar</b>. These run even while voice is paused.</p>`],

    ["voice", "Audio settings", `
      ${table([
        ["<b>Wake word</b>", `Currently <b>${W}</b>. Pick something you won't say by accident`],
        ["<b>When to listen</b>", "Wake word before every command, or stay awake after it for as many seconds as you set, up to 30. Say “stop listening” to end that early. <b>No time limit</b> keeps it listening until you do, or press Pause"],
        ["<b>Stay awake by voice</b>", `Say “${W}, stay awake” or “${W}, stay awake off” to switch the mode`],
        ["<b>Microphone</b>", "Which mic to use"],
        ["<b>Sound output</b> and <b>Volume</b>", "Where the sounds play, and how loud"],
        ["<b>Sounds</b>", "Each is off until you switch it on. <b>Play</b> lets you hear it"],
        ["<b>Pause</b> (bottom left)", "Ignores your voice until you press Resume"],
      ])}
      <h3>Second try with Whisper</h3>
      <p>When enabled, unclear commands after your wake word get a second pass with Whisper on this PC. Only the optional remote retry switch sends these clips to a service. Activity marks these commands <b>(second try)</b>.</p>
      <p>Record uses the configured transcription service if available. Enabling remote continuous listening sends every detected utterance, including background conversations. Spoken confirmations send command text to the configured speech service.</p>
      <h3>When each sound plays</h3>
      ${table([
        ["<b>Wake word heard</b>", "You said just the wake word and it's listening. Stay awake only"],
        ["<b>Stopped listening</b>", "The wait ran out, or you said “stop listening”. Stay awake only"],
        ["<b>Command done</b>", "The command was carried out"],
        ["<b>Command not done</b>", "It heard your wake word but couldn't do what followed"],
        ["<b>Something's wrong</b>", "The microphone is lost, or VRChat can't be found"],
      ])}
      <p>Changes apply straight away. <b>Themes</b> in the sidebar changes the colours and the size of text and buttons.</p>`],

    ["help", "If something's wrong", `
      <details><summary>Nothing happens when I talk</summary><ul>
        <li>Check the bottom left: it should show a green dot and “listening”, not “Paused”.</li>
        <li>Start with the wake word.</li>
        <li>Look at <b>Activity</b>. It lists only commands the app understood, so if yours isn't there, check the wording or microphone.</li></ul></details>
      <details><summary>It says VRChat isn't found, or didn't respond</summary><ul>
        <li>Make sure VRChat is running with OSC enabled.</li>
        <li>“Port 9001 is used by another app” means another OSC program is open, so updates may lag.</li></ul></details>
      <details><summary>“The recognizer doesn't know …”</summary><p>That word isn't in the speech model. Rename the toggle with everyday words.</p></details>
      <details><summary>“Can't flip … yet”</summary><p>The app doesn't know whether it's on. Say “on” or “off” once.</p></details>
      <details><summary>Toggles on a colour-coded menu do nothing</summary><p>Allow <b>Fix colour-coded menus</b> on <b>Permissions</b>, then switch to another avatar and back once.</p></details>
      <details><summary>An avatar isn't listed, or has no toggles</summary><p>Wear it once with OSC on. Toggles that only offer a multiple choice may need <b>+ Add control</b>.</p></details>`],

    ["new", "What's new", changes.map(([version, lines]) =>
      `<h3>${version}</h3><ul>${lines.map(line => `<li>${line}</li>`).join("")}</ul>`).join("")],

    ["contact", "Contact", `
      <p>Found a problem, or have a question or an idea? Message <b>projectvr</b> on Discord.</p>`],
  ];

  const dialog = document.createElement("dialog");
  dialog.id = "guide";
  dialog.innerHTML = `
    <header><b>How to use V2OSC</b><button class="close" title="Close (Esc)">✕</button></header>
    <nav>${sections.map(([id, title]) => `<button data-to="${id}">${title}</button>`).join("")}</nav>
    <article>${sections.map(([id, title, body]) => `<section id="g-${id}"><h2>${title}</h2>${body}</section>`).join("")}</article>`;
  document.body.append(dialog);

  dialog.querySelector(".close").onclick = () => dialog.close();
  dialog.onclick = e => {
    if (e.target === dialog) dialog.close();  // a click on the dimmed area
    const to = e.target.dataset.to;
    if (to) dialog.querySelector("#g-" + to).scrollIntoView({behavior: "smooth"});
  };
  window.openGuide = (wake, section) => {
    dialog.querySelectorAll(".wake").forEach(e => e.textContent = wake);
    dialog.showModal();
    dialog.querySelector("article").scrollTop = 0;
    if (section) dialog.querySelector("#g-" + section).scrollIntoView();
  };
})();
