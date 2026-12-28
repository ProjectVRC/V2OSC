# V2OSC

[![CI](https://github.com/ProjectVRC/V2OSC/actions/workflows/ci.yml/badge.svg)](https://github.com/ProjectVRC/V2OSC/actions/workflows/ci.yml)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](../LICENSE)

Change your VRChat avatar toggles by talking. V2OSC is a Windows app that listens for a wake word and sends your
command to VRChat over OSC.

> "Computer, glasses on."

![A list of avatar toggles with switches](showcase/shots/toggles.png)

## What it does

- **Toggles and sliders by voice**, read from your avatar's own OSC file. Rename them or add other words.
- **Presets:** save an outfit and say its name.
- **Avatar switching:** "Computer, wear fox."
- **VRChat commands:** camera, avatar size, mute, safe mode, and saved chatbox messages.
- **Automatic presets** when you go AFK, sit down or mute.
- **Speech recognition on your PC** with [Vosk](https://alphacephei.com/vosk/), plus an optional second try with
  Whisper. Your voice is not sent anywhere.

| Presets | Avatars |
| --- | --- |
| ![Choosing what a preset changes](showcase/shots/presets.png) | ![Avatars with voice names](showcase/shots/avatars.png) |

## Requirements

- Windows 10 or 11 with the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2) (Windows 11
  already has it)
- A microphone
- VRChat with OSC on: **Action Menu → Options → OSC → Enabled**
- Python 3.12 or newer, to run it from source

## Run from source

Install [Git LFS](https://git-lfs.com) first, so the icon and sounds are downloaded with the code. GitHub's
"Download ZIP" button doesn't include them, so clone instead.

```powershell
git lfs install
git clone https://github.com/ProjectVRC/V2OSC.git
cd V2OSC\python
python -m venv .venv
.venv\Scripts\pip install -r requirements.txt
.venv\Scripts\python scripts\fetch_models.py
.venv\Scripts\python app.py
```

`fetch_models.py` downloads the two speech models (about 275 MB) into `model\`.

## Using it

Say the wake word, then what you want. The **?** button in the app has the full guide.

| Say | What happens |
| --- | --- |
| "Computer, glasses on" / "off" | Turns a toggle on or off |
| "Computer, glasses" | Flips it |
| "Computer, muscle tone fifty" | Sets a slider |
| "Computer, undo" | Takes back your last command |
| "Computer, wear fox" | Switches to the avatar you named "fox" |

## Privacy and network use

- Audio is processed on your PC.
- V2OSC talks to VRChat on your own PC (OSC and OSCQuery).
- Avatar pictures are the only thing fetched from VRChat's servers, and only if you allow VRCX use. Those requests
  include the maker's Discord handle, as VRChat's rules for apps ask.
- V2OSC asks before it edits VRChat's avatar files or reads VRCX.
- Run from source, your settings are in `data\`, which git ignores. An installed copy keeps them in
  `%LOCALAPPDATA%\V2OSC`. **Don't attach that folder to an issue:** it holds your account and avatar IDs.

## Build the installer

You need [Inno Setup 6](https://jrsoftware.org/isinfo.php) and the models.

```powershell
python -m venv build\venv
build\venv\Scripts\pip install -r requirements.txt pyinstaller
build\venv\Scripts\python packaging\build.py
build\venv\Scripts\python packaging\check_private.py
```

The installer appears in `release\`. The last command fails if the build mentions your computer or avatar IDs.

## Tests

```powershell
.venv\Scripts\python -m unittest discover tests
```

The speech tests use Windows' built-in voice to make test audio. See [CONTRIBUTING.md](../CONTRIBUTING.md).

## Made with AI

V2OSC is vibecoded. An AI (Claude) wrote it from Project's prompts, and another AI (GPT-6.3 Astra) reviewed the main
parts and made the icon and sounds. No human programmer has gone through the code.

## Contact

Open an [issue](https://github.com/ProjectVRC/V2OSC/issues), or message **projectvr** on Discord.

## License

Copyright © 2026 Project.

V2OSC is free software: you can redistribute it and/or modify it under the terms of the
[GNU General Public License version 3](../LICENSE). It comes with no warranty.

The speech models and libraries it uses have their own licenses: see
[packaging/notices.txt](packaging/notices.txt).

V2OSC is a fan-made tool. It is not affiliated with or endorsed by VRChat Inc.
