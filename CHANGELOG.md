# V2OSC changes

## 2.11.0 (2026-12-26)

Second try with Whisper.

- "Second try with Whisper" on the Audio page (off by default). Vosk answers as before. When it hears the wake
  word but is unsure, or strings words into a sentence that is no command, faster-whisper base.en (CPU, int8)
  listens to the same audio; only a clear match with one of your sentences runs. Activity says "(second try)".
- Measured with computer voices on a set of real commands (68 per condition), off -> on: quiet 68 -> 68,
  fan noise 63 -> 65, someone talking over 19 -> 41, someone talking just before 68 -> 68. Whisper added no wrong
  command or false trigger of its own. About 0.8 s extra when it's asked. Not tried with a real voice or in game.
- The installer is larger (the model is 141 MB). secondtry.py stands in an empty "av" module so FFmpeg
  isn't shipped. `V2OSC.exe --check-speech file.wav report.txt` checks a built copy without the microphone.
- Astra (gpt-6.3-astra, high) reviewed it; all eight findings fixed: extra or missing words no longer match
  ("don't take a timed photo", "glasses of"), talk is no longer swallowed into the wake word ("my computer"),
  ".25 meters" isn't 25, switching off mid-listen cancels, sound-alike names need the exact one, a missing
  model file can't send it online, and no audio is kept while Whisper is off. The fixes weren't re-reviewed.

## 2.10.1 (2026-12-25)

- Announcements read "🤖 Computer >> Glasses on", so nobody takes them for typed messages. Confirmed
  working in game; actions.ANNOUNCE_ICON is the one place to change it.

## 2.10.0 (2026-12-25)

Announcements, and a default height.

- "Announce commands" on the Chatbox page (off by default): after a voice command works, the chatbox says what
  it did, such as "Computer: Glasses on". Nickname (empty = wake word) and "Hide names" ("Consider it done.").
  No ping. At most one line every 3 seconds, newest wins; a message you sent is left up for 10 seconds.
  Not announced: clicks, automatic presets, chatbox commands, panic, undoing a chatbox message.
- The Avatar size box is now the default height, which "reset size" goes to; saved for every avatar. Empty:
  back to the height you had before, as in earlier versions.
- Minimal testing, no Astra review. Not tried in game.

## 2.9.2 (2026-12-25)

- Fixed: "System default" microphone didn't follow a change made in Windows. It now reopens on the new one
  within about 2 seconds, and the Audio page shows the new names (devices.py asks Windows directly;
  sounddevice only looks at startup). Minimal testing: the default wasn't actually switched in Windows.

## 2.9.1 (2026-12-25)

- "Size one seventy eight" is 1.78 m; also "one oh five" and "one point seven eight". "Size twenty" is still
  20 m. Recognizer speed unchanged. Minimal testing, not tried in game.

## 2.9.0 (2026-12-25)

Stay awake by voice, and with no time limit.

- "Stay awake" / "stay awake off" (after the wake word) switch When to listen; a checkbox on the Audio page
  allows them (on by default). A toggle, preset or avatar name with the same words wins.
- "No time limit" checkbox: listening then ends only with "stop listening", Pause or a settings change.
- Activity shows "Started listening" and "Stopped listening".
- Minimal testing. Not tried in game.

## 2.8.0 (2026-12-25)

End of stay-awake.

- A "stopped listening" sound when the stay-awake wait runs out (own switch, off by default). Made from
  P1's voice by design/sounds/make_asleep.py, not by Astra.
- "Stop listening" ends stay-awake at once; the wake word still works. Not Pause.
- A command you started before the wait ran out still counts if it ends just after.
- Minimal testing. Not tried in game.

## 2.7.0 (2026-12-25)

Feedback sounds.

- Four sounds (assets/sounds, set "P1" by GPT-6.3 Astra, stereo): wake word heard, command done, not done,
  something's wrong. Each is off until switched on, on the Audio page, with volume, output device and Play.
- "Heard" plays only in stay-awake mode, on the wake word alone. "Not done" also covers a wake word followed
  by something not understood (nothing runs; Activity notes it, only while that sound is on).
- "Something's wrong": lost microphone, or a command while VRChat can't be found. An avatar switch VRChat
  refuses plays "not done".
- "System default" output follows Windows if the default changes while the app is open.
- Choose how long it stays awake after the wake word (1 to 30 seconds, default 10).
- The Voice page is now called Audio.
- Light testing only, no Astra code review. Sounds were never played aloud by the tests. Not tried in game.

## 2.6.0 (2026-12-25)

Drag to reorder, and fixes.

- Drag toggles (within their menu) and presets up and down; Save keeps the order. Your own presets and
  global ones can be mixed; the global ones keep one order on every avatar.
- Remove and Delete are red. The delete questions say it happens when you press Save.
- Deleting an added control set to "All avatars" also removes a copy added separately on another avatar
  if its parameter, name and type match.
- Fixes from a GPT-6.3 Astra review of 2.5.0 and 2.6.0, among them: saving on one avatar no longer renames
  a shared "Also changes" entry to that avatar's tag; "Test" twice puts every extra back; "Try" uses what's
  on screen; more than 40 extras are kept; a release the window never hears about can't leave a drag stuck.
- A re-check found more, fixed too: Test and Try follow renamed "Disabled" toggles, two Tests that share
  something each put their own back, shared "Also changes" entries show right on other avatars, and an
  avatar switch during Save can't show the old presets. Astra didn't check this last round.
- Left as is (rare): a separate copy whose VRCFury tag differs stays; a save that fails halfway through a
  delete needs the delete doing again by hand; removing a shared menu toggle from an added control of the
  same name on another avatar brings the original back.
- Not yet tried in game.

## 2.5.0 (2026-12-25)

One toggle can change several things.

- Edit toggles: "+ Add another" on any toggle. Voice, clicks, presets, Undo and Test change them all to
  the same value, so only the same type can be added. Flipping them in game ticks them in the list.
- "To change it, say" above the example, since the value shown there can't be typed.
- Not reviewed by Astra. Not yet tried in game.

## 2.4.0 (2026-12-25)

Choosing what an added control changes (ui/picker.js) replaces the long drop-down.

- Menus as folders on the left, their entries on the right with current value and type, and a search box.
- "Pick it in game": whatever VRChat reports changing after you press it is offered; things already
  changing on their own (face tracking and the like) are left out.
- Fixes from a GPT-6.3 Astra review before release (7 findings), among them: confirming the same choice no
  longer splits a control shared across avatars; slow slider moves are picked up; your click in the list
  stays; a re-uploaded avatar is pointed out instead of silently missing its new parameters.
- Not yet tried in game.

## 2.3.1 (2026-12-24)

- Removed "open camera": VRChat can't be told to open the camera over OSC, only to close it or
  change an open one. A photo with the camera closed now says to open it first.
- "Undo" covers camera zoom and switches, mute and unmute, and takes down a chatbox message. Photos,
  closing the camera and the moves say they can't be undone instead of undoing something older.
- The 3 s poll also reads the camera's settings, so there's an old value to go back to.

## 2.3.0 (2026-12-24)

VRChat commands, chatbox messages and automatic presets (actions.py, ui/game.js).

- VRChat page: camera (photo, timed photo, open, close, zoom, look at me, green screen, players,
  smoothing, lock), avatar size, mute and unmute, safe mode, and jump/turn/quick menu (off by default).
- Chatbox page: saved messages, said with "say ..."; only saved text can be spoken.
- Automatic page: a preset when you go AFK, sit or mute, with "Put things back" when it ends.
- Each kind of command has its own Voice switch. Your toggles, presets and avatar names win over them.
- "Undo" puts your size back. Saved in data/extras.json.
- Fixes from two GPT-6.3 Astra reviews before release: mute can't be pressed twice before VRChat
  answers; a failed save changes nothing; automatic presets ignore an avatar's first report and keep
  what you changed yourself; chat messages save as you type, in order.
- Not yet tried in game.

## 2.2.0 (2026-12-24)

Toggle names.

- A toggle only called "Toggle", "Enable" and the like takes its menu's name.
- Toggles with the same name in different menus get the menu in front.
- Rename a whole menu on Edit toggles; it applies on every avatar (data/menus.json).
- Fixed: a rename carried over to every toggle ending in the same word (one name appeared on
  other avatars). It now follows only the same toggle.
- Saved names and presets move with a toggle when VRCFury's tag changes. The old setup file is
  kept as .before-retag.
- Fixes from two GPT-6.3 Astra reviews: saving a page opened before something changed no longer
  deletes or renames what you didn't touch; shared settings and global presets never cross between
  left and right or guess between look-alikes; deleting one shared control keeps another's original;
  renames made in 2.1 are brought over (to renames.json) only where it's certain which toggle was meant.

## 2.1.1 (2026-12-24)

- A "What's new" list in the guide; the version number at the bottom right opens it.
- The first version shared.

## 2.1.0 (2026-12-24)

Ready to share.

- An installer (made in release\). An installed copy keeps your files in
  %LOCALAPPDATA%\V2OSC.
- Asks before editing VRChat's avatar files or using VRCX; both can be changed on the new
  Permissions page. A VRCX database you've moved is found, or can be chosen.
- A clearer message when VRChat hasn't written an avatar's file yet.
- Picture downloads follow VRChat's rules for apps: one request a second at most, a longer and
  longer pause after errors (ten minutes or more if told to stop), and deleted pictures aren't
  asked for again for a week. Each request tells VRChat how to reach the maker.
- A contact (projectvr on Discord) in the opening pop-up and in the guide.
- Security fixes from GPT-6.3 Astra's review: the window can't be sent to another page; the
  installer only clears its own old folder; the colour fix only touches avatar files and never
  overwrites a backup; web requests stay on VRChat's own addresses; Pause releases the
  microphone; a missing microphone says so instead of using another one.

## 2.0.7 (2026-12-24)

- A warning that the app is AI-made, shown when it opens until you tick "Don't show this again".
- Credit for Project as the prompter, bottom right and in the warning.

## 2.0.6 (2026-12-24)

- Save is greyed out until you change something.

## 2.0.5 (2026-12-24)

- Activity page: a Clear button.

## 2.0.4 (2026-12-24)

- Drag the line beside the left menu, or between columns on Edit toggles and Presets, to resize
  them. Double-click to reset. Your widths are remembered.

## 2.0.3 (2026-12-24)

- Avatars page: sort by newest or oldest upload, last update or name. Dates come from VRCX.
- Themes page: text and button size (Default, Medium, Large).

## 2.0.2 (2026-12-24)

- Voice page: "System default" now says which microphone that is.

## 2.0.1 (2026-12-24)

Fixes, mostly from a GPT-6.3 Astra check of 2.0.0.

### Settings and presets that could be lost
- Stopping "All avatars" now gives each avatar back its own names, removals and added controls.
- Saving more than once could delete a global preset from every avatar.
- A new added control plus a new global preset in the same save now keeps the preset.
- Saving while the app was reading the same file could fail.
- With "All avatars": turning it off elsewhere no longer removes your own control from the avatar
  you made it on, and saving no longer deletes a control you made or swaps which setting applies.
- A global preset keeps every step, including a toggle on one avatar that is a slider on another,
  and plain Save no longer changes which toggle a step applies to.
- The page is locked for the moment a Save takes.

### Wrong behaviour
- A shared control now matches the exact setting first, before going by name.
- A slow check of the game can no longer switch the app back to an old avatar.
- Picking another avatar in Edit or Presets locks the page while it loads.
- Presets keep whole-number settings (they were turned into on/off).
- Undo says when it can't restore something, instead of undoing something older.
- Undo only includes knock-on changes from the half second after a command.
- Reloading an avatar clears its toggle undo history.
- A long name you type back (such as "... Active") stays.

### Window
- Try says when something wasn't applied, and greys out if you change avatar.
- The Avatars page follows the avatar you're wearing.
- Live updates keep your text selection and keyboard focus.
- Deleting a control you added asks first.
- A preset named like a toggle command (such as "goggles off") now warns you.
- Leaving a page during Save no longer causes an error.

## 2.0.0

New design with themes, global presets and toggles, type and value readouts.
