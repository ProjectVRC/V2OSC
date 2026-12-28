/** What's new, for the people using the app: add the new version at the top, in plain words. */
export const CHANGES: { version: string; lines: string[] }[] = [
  {
    version: '0.4.0 · Rust',
    lines: [
      'Whisper Base English now runs locally for second tries. Vosk handles continuous speech boundaries and quiet commands. Remote retries are optional on Audio.',
      'The sounds are as loud as in the Python version again.',
      'V2OSC remembers Pause or Resume when you close it, so it no longer starts paused every time.',
      'Voice commands play the right sound again: “stay awake” is no longer silent, and a command that can’t be done plays one sound instead of two.',
    ],
  },
  {
    version: '0.3.0 · Rust',
    lines: [
      'Import Python setups from Permissions. Improved automatic names, linked preset steps, undo and Whisper retries.',
    ],
  },
  {
    version: '0.2.0 · Rust',
    lines: [
      'V2OSC now runs in Tauri. Resume starts local listening. Record uses the speech service shown above the page when configured. Audio has optional Whisper and Kokoro settings.',
    ],
  },
  {
    version: '2.11.0',
    lines: [
      "Second try with Whisper (tick it on the Audio page): when your wake word is heard but the rest isn't clear, such as with someone talking over you, a second recognizer listens again.",
    ],
  },
  {
    version: '2.10.1',
    lines: [
      "Announcements now start with a robot, so it's clear you didn't type them: “🤖 Computer >> Glasses on”.",
    ],
  },
  {
    version: '2.10.0',
    lines: [
      'Announce commands: the chatbox can say what V2OSC did, such as “Computer: Glasses on”, with a nickname you choose. Switch it on at the bottom of the Chatbox page. “Hide names” keeps your toggle names private.',
      'The box under Avatar size is now your default height, which “reset size” brings you back to.',
    ],
  },
  {
    version: '2.9.2',
    lines: [
      'On “System default”, the microphone now follows when you change the default in Windows.',
    ],
  },
  {
    version: '2.9.1',
    lines: ['Sizes can be said the usual way: “size one seventy eight” is 1.78 m.'],
  },
  {
    version: '2.9.0',
    lines: [
      'Say “stay awake” or “stay awake off” after your wake word to switch that mode. You can turn these off on the Audio page.',
      'A “No time limit” box for stay awake. It then listens until you say “stop listening” or press Pause.',
      'Activity shows when it started and stopped listening.',
    ],
  },
  {
    version: '2.8.0',
    lines: [
      'A “stopped listening” sound for when stay awake ends. Switch it on on the Audio page.',
      'Say “stop listening” to end stay awake early.',
    ],
  },
  {
    version: '2.7.0',
    lines: [
      "Sounds for when a command is done, isn't done, or something's wrong. Switch on the ones you want on the Audio page, with their volume and output.",
      'Choose how long it stays awake after the wake word, up to 30 seconds.',
      'The Voice page is now called Audio.',
    ],
  },
  {
    version: '2.6.0',
    lines: [
      'Drag toggles and presets up and down to put them in the order you like, then press Save.',
      'The Remove and Delete buttons are red.',
      "“Test” twice now puts everything on a toggle back as it was, and “Try” includes changes you haven't saved.",
      'Fixed saved “Also changes” entries being renamed when you saved from another avatar.',
      'Deleting an added control set to “All avatars” also removes a copy with the same name that you added separately on another avatar. Deletions happen when you press Save.',
    ],
  },
  {
    version: '2.5.0',
    lines: [
      'One toggle can now change several things: “+ Add another” on Edit toggles.',
      'Edit toggles now says how to change a value: by saying it.',
    ],
  },
  {
    version: '2.4.0',
    lines: [
      'A new way to choose what an added control changes: folders for each menu, a search box and current values.',
      '“Pick it in game”: flip the toggle in your VRChat menu and V2OSC picks it up.',
    ],
  },
  {
    version: '2.3.1',
    lines: [
      'Undo now works for the camera (zoom and its on/off settings), mute and unmute, and chatbox messages.',
      "Removed “open camera”: VRChat doesn't let apps open it. Open it in game, then use the other camera commands.",
    ],
  },
  {
    version: '2.3.0',
    lines: [
      'New VRChat page: take photos, work the camera, change your size, mute and unmute, and turn on Safe Mode by voice.',
      'Jump, turn and quick menu commands, off until you switch them on.',
      'New Chatbox page: save messages and say “say …” to send them.',
      'New Automatic page: run a preset when you go AFK, sit down or mute, and put things back after.',
    ],
  },
  {
    version: '2.2.0',
    lines: [
      "Clearer toggle names: one only called “Toggle” now takes its menu's name, and toggles that shared a name get their menu in front.",
      'Rename a whole menu on Edit toggles. It applies on every avatar with that menu.',
      'Renaming a toggle no longer renames others that end in the same word.',
      'Your names and presets are kept when an avatar is re-uploaded with new VRCFury tags.',
      'Fixed several ways saved names and shared settings could be lost or reach the wrong toggle.',
    ],
  },
  {
    version: '2.1.1',
    lines: ["This What's new list. Click the version number at the bottom right to open it."],
  },
  {
    version: '2.1.0',
    lines: [
      'V2OSC has an installer.',
      "It asks before editing VRChat's avatar files or using VRCX. Change your answer on the Permissions page.",
      "Avatar pictures download gently, so VRChat isn't flooded with requests.",
      'Safety fixes. Pause now turns the microphone off.',
    ],
  },
  { version: '2.0.7', lines: ['A note that the app is AI-made, shown when it opens.'] },
  { version: '2.0.6', lines: ['Save is greyed out until you change something.'] },
  { version: '2.0.5', lines: ['You can clear the Activity list.'] },
  { version: '2.0.4', lines: ['Drag the lines between columns to resize them.'] },
  {
    version: '2.0.3',
    lines: [
      'Sort your avatars by upload date or name.',
      'Choose a text and button size on the Themes page.',
    ],
  },
  { version: '2.0.2', lines: ['The Voice page shows which microphone is the system default.'] },
  { version: '2.0.1', lines: ['Fixed settings and presets that could be lost when saving.'] },
  {
    version: '2.0.0',
    lines: ['A new design with themes, and toggles and presets that work on all your avatars.'],
  },
];
