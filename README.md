# V2OSC

[![CI](https://github.com/ProjectVRC/V2OSC/actions/workflows/ci.yml/badge.svg)](https://github.com/ProjectVRC/V2OSC/actions/workflows/ci.yml)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

Control your VRChat avatar by voice. V2OSC is a Windows app that listens for a wake word and sends commands to VRChat over OSC.

> “Computer, glasses on.”

![Fox wearing glasses, with clothing switches and a tail wag slider](docs/screenshots/now-wearing.png)

## What it does

- Rename toggles and sliders or give them other voice commands, like “specs” for glasses.
- Save an outfit as a preset and say “Computer, cozy” to put it on.
- Give avatars voice names and switch with “Computer, wear fox.”
- Control the camera, change your height, mute yourself or send saved chatbox messages.
- Run presets automatically when you sit down, go AFK or mute.
- Recognize speech on your PC with Vosk and optionally retry unclear commands with Whisper.

| Presets | Avatars |
| --- | --- |
| ![The cozy preset turns on the hoodie, headphones and scarf and turns off the jacket](docs/screenshots/presets.png) | ![Robot, Cat and Fox with their voice names and Fox selected](docs/screenshots/avatars.png) |

<details>
<summary>See Edit toggles, Chatbox and Audio</summary>

### Edit toggles

![Glasses with “specs” as an alternate voice command](docs/screenshots/editor.png)

### Chatbox

![Chatbox shortcuts pair spoken phrases with messages to send in VRChat](docs/screenshots/chatbox.png)

### Audio

![Audio settings for the wake word, listening mode, microphone, Whisper and chimes](docs/screenshots/audio.png)

</details>

## Run the app

This Rust and Tauri 2 edition replaces the [Python app](https://github.com/ProjectVRC/V2OSC/tree/a54f4c9). You can keep both installed, but only one can be open at a time.

Install [Git LFS](https://git-lfs.com) before cloning, so the icon and sounds are downloaded with the code. GitHub's "Download ZIP" button doesn't include them.

Install Rust with the MSVC toolchain, Visual Studio C++ build tools, CMake, LLVM with libclang and WebView2. From this folder run `./prepare-offline.ps1` once for local speech, build the pages with `pnpm --dir web install` and `pnpm --dir web build`, then `cargo run --locked`. The script downloads the Windows x64 Vosk libraries, English Vosk model and Whisper base.en weights and verifies their SHA-256 hashes. The offline installer includes all three. The app embeds the pages built from `web/`, so also install Node 26 and pnpm 12 to build from source. The finished program needs neither.

1. Enable OSC in VRChat. V2OSC reads the newest JSON for each avatar under `%USERPROFILE%\AppData\LocalLow\VRChat\VRChat\OSC\*\Avatars`. Open Avatars to rescan.
2. The app checks the running VRChat process for OSCQuery every three seconds. Switch avatars in VRChat if it is still waiting for the active avatar. It listens on loopback UDP 9001 for `/avatar/change` and parameter updates. Commands go to loopback UDP 9000. “Sent” means the packet was sent, without confirmation from the game.
3. Use the controls or type “Computer, hat on”, “Computer, set tint to fifty percent” or “Computer, style 2”. Use the parameter names shown for the active avatar. Floats use 0–100 percent and integers use 0–255. A boolean name alone toggles it only when its value is known.
4. Select an avatar and give it a voice alias such as “fox” to enable “Computer, wear fox”. Aliases are saved locally. Ambiguous commands are rejected.

## Controls and persistence

- The microphone is paused the first time. Press Resume for continuous listening. V2OSC remembers Pause or Resume when you close it, and starts that way next time. Vosk listens locally in quarter-second chunks and detects phrase boundaries. Enable Whisper in Audio to retry unclear commands after a recognized wake word. This keeps up to ten seconds of audio in memory and loads the English model on first use. Set V2OSC_WHISPER_MODEL to override the model file path. Use Audio to select devices, chimes, volume, wake word, and whether the app stays awake between commands. Pause releases the microphone.
- Edit toggles lets you rename controls and menus, add aliases, use the in-game picker, and link additional parameters. Save commits the editor and preset changes together. Presets can capture known current values, include multiple typed changes and apply across avatars. Say “Computer, undo” to restore known previous values.
- VRChat controls the camera, size, mute, safe mode and optional movement commands. Configure “Computer, say …” shortcuts and announcements in Chatbox. Automatic can run presets on AFK, seated and mute transitions, even while listening is paused.
- Permissions controls read-only VRCX database access, VRChat thumbnail downloads and optional colour-coded OSC file repairs. Originals are saved in `%LOCALAPPDATA%\V2OSC-Rust\backups`, in a folder for each VRChat account. Switch avatars after a repair so VRChat reloads the edited file.
- V2OSC finds VRCX's database by itself, including a moved one. You can choose another file on Permissions. It is checked before it is saved. V2OSC opens it read-only, also while VRCX is running.
- Permissions → Presets and names exports presets, control names and avatar voice names to one JSON file you can share or keep as a backup. Settings, chat messages and Automatic rules stay out. Importing shows what is new, keeps yours unless you choose Replace matching, and first saves `%LOCALAPPDATA%\V2OSC-Rust\before-setup-import-*.json`. See [the format](docs/portable-format.md).
- Only one program should take voice commands, or each toggle flips twice. If VRCXD's PC agent or another V2OSC is already listening, Resume says so and stays paused. “Listen anyway” overrides this until you close V2OSC. V2OSC also pauses if one starts later. Other programs can join in through [the voice claim](docs/voice-owner.md).
- The Rust edition keeps settings in `%LOCALAPPDATA%\V2OSC-Rust\profile.json`. It can import Python profiles without writing to the source folder. Activity and undo history are session-only.

## Import a Python profile

When no Rust profile exists, V2OSC first checks `%LOCALAPPDATA%\V2OSC` for the installed Python app's data. Development builds also check the `data` directory here, where the Python app kept its settings when run from source. The first recognized profile is copied once. A damaged file is skipped and the rest is imported.

For another location or an existing Rust profile, open **Permissions → Import Python settings**, select the data folder containing `settings.json` and the `avatars` directory, then confirm. This replaces the Rust profile and reloads the app. It stops at a damaged file and names it. Save outstanding edits first. A copy of the previous profile is kept as `%LOCALAPPDATA%\V2OSC-Rust\before-import-*.json`. To restore it, close V2OSC and copy that backup over `profile.json`.

The importer reads the wake word, listening mode, devices, sounds, appearance, avatar aliases, control and menu renames, linked parameters, local and shared presets, order, chat, announcements, game groups and automatic actions. Imported automation can run while the microphone is paused. Review the Automatic and Chatbox pages before connecting to VRChat.

Listening is paused after an import. VRCX reading, colour-menu file changes, remote retries, remote listening and spoken confirmations require fresh opt-in. The local Whisper preference carries over. Remote retries require an explicit selection even when an STT URL is configured. Device names can differ from the ones Python used. Check Audio if the old device is unavailable.

## Privacy and network use

- By default your voice is processed on your PC and not sent anywhere. Audio is kept in memory only.
- V2OSC talks to VRChat on your own PC (OSC and OSCQuery).
- Avatar pictures are the only thing fetched from VRChat's servers, and only if you allow VRCX use. Those requests
  include the maker's Discord handle, as VRChat's rules for apps ask. When VRChat refuses one, V2OSC stops asking for a
  while.
- V2OSC asks before it edits VRChat's avatar files or reads VRCX.
- Your voice or commands leave the PC only if you set up a [speech server](#optional-speech-services):
  - **Record** sends its clip, up to eight seconds, to the speech-to-text server as soon as one is set. There is no
    separate switch for this in the app.
  - Two switches on Audio, off by default, send more to that server: one sends all speech it detects while listening, with
    or without the wake word. The other sends only unclear commands after the wake word, for a second try.
  - Spoken confirmations, off by default, send the text of your command to the text-to-speech server.
- [VRCXD](#optional-vrcxd-avatar-details), if you set it up and allow it, is asked for your avatar list. No audio or
  commands go there.
- Your settings are in `%LOCALAPPDATA%\V2OSC-Rust`. **Don't attach that folder to an issue:** it holds your avatar IDs,
  and its backups hold VRChat's own avatar files. The older Python app's folder, `%LOCALAPPDATA%\V2OSC`, holds your
  account and avatar IDs too. An exported setup file also contains avatar IDs.

## Optional speech services

Both services start disabled. Configure each independently with environment variables before launch. Use a server origin with no path, HTTPS for remote services or HTTP on loopback. Tokens stay in the Rust process. Only configure servers you trust. Record uses local Vosk unless an STT URL is configured. With a URL, Record sends the entire clip on stop or after eight seconds, including any background audio. Audio offers separate switches for sending all detected speech or retrying unclear offline wake-word commands through Whisper. Spoken confirmations send command text to the speech service when enabled.

[Speaches](https://github.com/speaches-ai/speaches) can serve faster-whisper and Kokoro together. For a separately running OpenAI-compatible server on port 8000, use PowerShell as follows. Match the model IDs to the ones installed on your server.

```powershell
$env:V2OSC_STT_URL = 'http://127.0.0.1:8000'
$env:V2OSC_STT_MODEL = 'Systran/faster-whisper-base.en'
$env:V2OSC_TTS_URL = 'http://127.0.0.1:8000'
$env:V2OSC_TTS_MODEL = 'speaches-ai/Kokoro-82M-v1.0-ONNX'
cargo run --locked
```

| Setting | Default openai API | vrcxd API |
| --- | --- | --- |
| V2OSC_STT_API | /v1/audio/transcriptions, multipart WAV, JSON text | /v1/rehearse, base64 PCM, JSON transcript |
| V2OSC_TTS_API | /v1/audio/speech, PCM output | /v1/speak, PCM output |

Set either API variable to `vrcxd` to use that contract. Set `V2OSC_STT_TOKEN` and `V2OSC_TTS_TOKEN` independently for bearer authentication. The VRCXD voice worker serves transcription. Its proxy needs a separate synthesizer for /v1/speak. Use a voice token authorized for the endpoint. Both adapters send English mono 16 kHz signed 16-bit audio for transcription and request Kokoro voice `af_heart` with raw mono 24 kHz signed 16-bit little-endian output for playback.

## Optional VRCXD avatar details

With your own [VRCXD](https://github.com/hhvrc/VRCXD) server, the Avatars page can show authors, last worn dates and favorites. It is off by default and V2OSC works fully without it.

1. On the server, set `VRCX__MCP__ENABLED=true`, then create a token for your account under **Assistant access (MCP)** in VRCXD's settings. The token is read-only, covers that one account and can be revoked.
2. Before launching V2OSC, set `V2OSC_VRCXD_URL` to the server origin (HTTPS, or HTTP on loopback, no path) and `V2OSC_VRCXD_TOKEN` to the token. Only tokens starting with `vrcxd_mcp_` are accepted, so a full server token is refused.
3. Turn it on under **Permissions**.

V2OSC only reads your avatar list. The token stays in the Rust process, and a changed server address needs a new approval.

## Windows packaging and tests

Run the following in PowerShell with Node 26 and pnpm 12.

```powershell
./prepare-offline.ps1
pnpm --dir web install
pnpm --dir web test
pnpm --dir web build
cargo test --locked --workspace -- --include-ignored
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --release
pwsh -NoProfile -File tests/migration.ps1
pwsh -NoProfile -File tests/migration.ps1 -SyntheticVoice
npx --yes @tauri-apps/cli@2 build --bundles nsis --config tauri.offline.conf.json
```

Building an installer also writes `THIRD_PARTY_LICENSES.txt`, with the license of everything in it. Then check that the installer doesn't mention your computer or real VRChat IDs. Install [7-Zip](https://www.7-zip.org) first, so the check can look inside it.

```powershell
node scripts/check-private.mjs
```

Only share programs built this way. A plain `cargo build --release` has your home folder's path in it.

The offline installer appears under `target/release/bundle/nsis/`. It installs into `%LOCALAPPDATA%\Programs\V2OSC-Rust` and leaves the Python app and its settings alone. Uninstalling keeps your settings unless you tick "Delete the application data", which deletes `%LOCALAPPDATA%\V2OSC-Rust` with the backups in it. The two optional speech tests need the native runtime and Windows speech synthesis. Plain `cargo test --locked` skips those tests. For local OSC fixtures, set `V2OSC_OSC_PORT` to a non-default destination such as 29120. The listener uses the next port and OSCQuery polling is disabled for that run.

The Windows migration smoke test runs the release executable with a temporary Python profile, isolated WebView2 storage and a private loopback port pair. It waits for the editor to show the imported control and each OSC state change, checks the exact Send and Undo packets, and reports packet timing and source ports on failure. The `-SyntheticVoice` run feeds a spoken “robot cap on” through a WAV file that stands in for the microphone and checks the same packets without typing the command. Both can run while your own V2OSC is open.

## Differences from Python 2.11

The pages keep the original look, rewritten in SvelteKit. They show what the program reports and hold what you are editing. Rust does the rest: microphone and sounds, Vosk and Whisper, command matching, presets, automation, setup files, OSC and VRCX. Continuous local listening uses streaming Vosk and optional CPU inference through whisper.cpp. Continuous REST listening uses a level threshold and eight-second clips. Automatic names use menu context and skip noisy parameters. Undo tracks indirect boolean and integer changes for half a second. `crates/core/tests/fixtures/retry-cases.json` holds what the Python retry matcher decided, and the tests hold this one to it.

## Made with AI

V2OSC is vibecoded. An AI (Claude) wrote the original Python app from Project's prompts, and another AI (GPT-6.3 Astra)
reviewed the main parts and made the icon and sounds, which this edition still uses. Claude wrote the Rust edition from
HeavenVR's prompts, and other Claude agents reviewed it. No human programmer has gone through the code of either.

## Contact

Open an [issue](https://github.com/ProjectVRC/V2OSC/issues), or message **projectvr** on Discord. See [CONTRIBUTING.md](CONTRIBUTING.md) before a pull request.

## License

Copyright © 2026 Project. V2OSC is free software under the [GNU General Public License version 3](LICENSE) and comes with no warranty. The software it includes has its own licenses. Installers list them in `THIRD_PARTY_LICENSES.txt`, and those of the speech software are in [VOSK-NOTICES.txt](VOSK-NOTICES.txt).

V2OSC is a fan-made tool. It is not affiliated with or endorsed by VRChat Inc.
