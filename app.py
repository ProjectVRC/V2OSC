"""V2OSC: voice control for VRChat avatar toggles."""
import ctypes
import http.client
import os
import re
import sys
import time
import traceback
import winreg

import webview

import actions
import commands
import core as core_module
import names
import sounds
import voice
import vrchat
from version import VERSION

ROOT = os.path.dirname(os.path.abspath(__file__))
# Physics, contact and bookkeeping values that are never menu buttons.
NOISE = re.compile(r"/Latched$|_(IsPosed|IsGrabbed|Angle|Stretch|Squish)$|^(VF\d*_.*(CollisionTag|TC_current)|OGB/|pcs/contact)")


class Api:
    """What the window is allowed to call. Names starting with _ stay private."""

    def __init__(self, core):
        self._core = core
        self._pictures = {}
        self._missed = {}  # avatar_id -> when its picture last failed

    def state(self):
        core = self._core
        with core.lock:
            avatar = core.avatar
            controls = [{**c, "value": core.shown(c)}
                        for c in core.controls if c.get("use", True)]
            return {"release": VERSION, "avatar": avatar and {"id": avatar["id"], "name": avatar["name"], "loaded": avatar["loaded"]},
                    "controls": controls, "heard": core.heard, "notice": core.reload_notice or core.notice,
                    "log": [dict(entry) for entry in core.log],
                    "status": dict(core.status), "settings": dict(core.settings),
                    # So the Audio page can follow a change made in Windows.
                    "defaults": [voice.default_microphone(), sounds.default_speaker()],
                    "presets": [dict(p) for p in core.presets], "live": core.game.live(),
                    "clashes": commands.clashing_names(
                        commands.table(core.controls, core.presets)[1])}

    def avatars(self):
        core = self._core
        core.files = vrchat.avatar_files()
        core.refresh_thumbs()
        result = []
        dates = vrchat.upload_dates(core.vrcx())
        for avatar_id, path in sorted(core.files.items(),
                                      key=lambda kv: os.path.getmtime(kv[1]), reverse=True):
            try:
                name = vrchat.read_avatar(path)["name"]
            except (OSError, ValueError):
                continue
            suggestion = names.spoken(names.clean(name))
            result.append({"id": avatar_id, "name": name,
                           "voice": ", ".join(core.voice_names.get(avatar_id, [])),
                           "suggestion": suggestion,
                           "uploaded": dates.get(avatar_id, ("", ""))[0],
                           "updated": dates.get(avatar_id, ("", ""))[1],
                           "saved": os.path.exists(core.setup_path(avatar_id))})
        result.sort(key=lambda a: not a["voice"])  # named ones first, else newest first
        return result

    def picture(self, avatar_id):
        core = self._core
        if not isinstance(avatar_id, str) or not core_module.AVATAR_ID.fullmatch(avatar_id):
            return None
        if not core.settings["use_vrcx"]:
            return None
        if avatar_id in self._pictures:
            return self._pictures[avatar_id]
        if time.monotonic() - self._missed.get(avatar_id, float("-inf")) < 600:
            return None
        if avatar_id not in core.thumbs:
            core.refresh_thumbs()  # VRCX may know it by now
        try:
            found = vrchat.thumbnail(avatar_id, core.thumbs.get(avatar_id),
                                     os.path.join(core.data, "thumbs"),
                                     lambda: core.settings["use_vrcx"])
        except vrchat.Later:
            return None  # not a miss: nothing was asked for
        except (OSError, ValueError, http.client.HTTPException):
            found = None
        if not core.settings["use_vrcx"]:
            return None  # you said no while it was downloading
        if found:
            self._pictures[avatar_id] = found
        else:
            self._missed[avatar_id] = time.monotonic()
        return found

    def editor(self, avatar_id):
        avatar = self._core.load_avatar(avatar_id)
        if avatar is None:
            return None
        controls = self._core.build_controls(avatar)
        self._core.opened(avatar_id, controls)
        used = {c["param"] for c in controls} | {e["param"] for c in controls for e in c.get("more", [])}
        params, seen = [], {}
        for p in sorted(avatar["params"], key=lambda p: names.choice_label(p["param"]).lower()):
            if p["param"] not in used and NOISE.search(p["param"]):
                continue
            # The window shows the label; the parameter name stays underneath.
            label = names.choice_label(p["param"])
            seen[label] = seen.get(label, 0) + 1
            if seen[label] > 1:
                label = f"{label} ({seen[label]})"
            params.append({**p, "label": label})
        return {"id": avatar_id, "name": avatar["name"], "controls": controls, "params": params,
                "presets": self._core.editor_presets(avatar_id, core_module.active(controls))}

    def defaults(self, avatar_id):
        return self._core.default_controls(avatar_id)

    def save(self, avatar_id, controls, presets, acts=None):
        ok = self._core.save_setup(avatar_id, controls, presets, acts)
        # The window carries on from what was actually saved, not its own older copy.
        return {"ok": ok, "warning": self._core.preset_problems(avatar_id) if ok else "",
                "editor": self.editor(avatar_id) if ok else None}

    def rename_menu(self, originals, new):
        return self._core.rename_menu(originals, new)

    def apply_preset(self, avatar_id, name, steps, extras=None):
        return self._core.press_preset(avatar_id, str(name), steps, extras)

    def current_values(self, avatar_id):
        return self._core.current_values(avatar_id)

    def readings(self, avatar_id):
        return self._core.readings(avatar_id)

    def pick_start(self, avatar_id, known=()):
        return self._core.start_picking(avatar_id, [a for a in known if isinstance(a, str)])

    def pick_read(self, avatar_id):
        return self._core.picked_up(avatar_id)

    def pick_stop(self):
        self._core.stop_picking()

    def press(self, avatar_id, param, value):
        return self._core.press(avatar_id, param, value)

    def try_param(self, avatar_id, param, extra=()):
        result = self._core.test_param(avatar_id, param, [e for e in extra if isinstance(e, str)])
        if result == "Sent":
            self._core.note(f"Tested {names.choice_label(param)}")
        return result

    def wear(self, avatar_id):
        return self._core.wear(avatar_id)[1]

    def set_voice_name(self, avatar_id, text):
        return self._core.set_voice_name(avatar_id, text)

    def microphones(self):
        return voice.microphones()

    def default_microphone(self):
        return voice.default_microphone()

    def speakers(self):
        return sounds.speakers()

    def default_speaker(self):
        return sounds.default_speaker()

    def play_sound(self, name):
        """The Play buttons: hear one whether or not it's switched on."""
        if name in sounds.NAMES:
            self._core.sound(name)

    def game_page(self):
        core = self._core
        with core.lock:
            return {**core.game.page(core.taken_phrases()), "live": core.game.live(),
                    "presets": core.preset_names(), "here": [p["name"] for p in core.presets],
                    "wearing": bool(core.avatar)}

    def game_press(self, phrase):
        """A button on the VRChat page. Only the built-in commands can be asked for."""
        with self._core.lock:
            what = actions.EVERY_PHRASE.get(phrase)
            return self._core.game.do(*what)[1] if what else ""

    def game_number(self, kind, value):
        if kind != "zoom" or isinstance(value, bool) or not isinstance(value, (int, float)):
            return ""
        with self._core.lock:
            return self._core.game.do(kind, value)[1]

    def save_height(self, value):
        """The height "reset size" goes to. None forgets it."""
        if value is not None and actions.clean_height(value) is None:
            return "That isn't a size"
        with self._core.lock:
            return self._core.note(self._core.game.save_height(value)[1])

    def set_announce(self, on, nickname, hide):
        with self._core.lock:
            self._core.game.set_announce(on, nickname, hide)

    def send_chat(self, text):
        with self._core.lock:
            return self._core.game.do("chat", str(text))[1]

    def set_group(self, key, on):
        with self._core.lock:
            self._core.game.set_group(key, on)
            self._core.invalidate()

    def save_chat(self, rows, sound):
        core = self._core
        with core.lock:
            said = core.game.phrases()
            core.game.set_chat(rows, sound)
            if core.game.phrases() != said:  # saving as you type mustn't restart listening
                core.invalidate()
            return core.game.page(core.taken_phrases())["chat"]

    def set_auto(self, key, start, end, restore):
        with self._core.lock:
            self._core.game.set_auto(key, start, end, restore)

    def clear_log(self):
        with self._core.lock:
            self._core.log.clear()

    def set_setting(self, key, value):
        core = self._core
        allowed = {"wake": str, "mode": str, "mic": str, "listening": bool, "theme": str, "sort": str, "size": str, "widths": dict, "skip_welcome": bool,
                   "fix_files": bool, "use_vrcx": bool, "wait": int, "volume": int, "speaker": str,
                   "forever": bool, "stay_commands": bool, "whisper": bool,
                   **{"sound_" + name: bool for name in sounds.NAMES}}
        if key not in allowed or not isinstance(value, allowed[key]):
            return False
        if allowed[key] is int:
            if isinstance(value, bool):
                return False
            low, high = (1, 30) if key == "wait" else (0, 100)
            value = min(max(value, low), high)
        if key == "wake" and not value.strip():
            return False
        if key == "widths":
            value = {k: v for k, v in value.items() if isinstance(v, int) and 100 <= v <= 600}
        with core.lock:
            core.settings[key] = value.strip() if key == "wake" else value
            core.save_settings()
            if key in ("wake", "mode", "mic", "listening", "forever"):
                core.stop_waiting(announce=False)
            if key in ("wake", "mode", "mic", "listening", "stay_commands"):
                core.invalidate()
        if key == "use_vrcx":
            self._forget_pictures()
        if key == "fix_files" and value:
            core.repair_all()
            if core.avatar:
                core.switch(core.avatar["id"])
        return True

    def _forget_pictures(self):
        self._core.refresh_thumbs()
        self._pictures.clear()
        self._missed.clear()

    def vrcx_status(self):
        core = self._core
        return {"installed": vrchat.vrcx_installed(), "chosen": core.settings["vrcx_path"],
                "path": core.vrcx() or ""}

    def choose_vrcx(self, forget=False):
        """Point at a VRCX database somewhere unusual. "" goes back to finding it."""
        path = ""
        if not forget:
            picked = webview.windows[0].create_file_dialog(
                webview.FileDialog.OPEN, file_types=("VRCX database (*.sqlite3)", "All files (*.*)"))
            if not picked:
                return ""
            path = picked[0]
        if path and not vrchat.is_vrcx_database(path):
            return "That file isn't a VRCX database."
        with self._core.lock:
            self._core.settings["vrcx_path"] = path
            self._core.save_settings()
        self._forget_pictures()
        return ""


ICON = os.path.join(ROOT, "assets", "v2osc.ico")


def set_window_icon():
    """pywebview on Windows shows Python's icon unless told otherwise."""
    user32 = ctypes.windll.user32
    user32.FindWindowW.restype = user32.LoadImageW.restype = ctypes.c_void_p
    user32.SendMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_void_p, ctypes.c_void_p]
    window = user32.FindWindowW(None, "V2OSC")
    for which, size in ((0, 16), (1, 48)):  # title bar, taskbar
        icon = user32.LoadImageW(None, ICON, 1, size, size, 0x10)  # an .ico, from file
        if window and icon:
            user32.SendMessageW(window, 0x80, which, icon)


def webview2_installed():
    """Windows 11 has it. Without it the window would be an ancient, broken browser."""
    key = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
    for root, path in ((winreg.HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\" + key),
                       (winreg.HKEY_LOCAL_MACHINE, "SOFTWARE\\" + key),
                       (winreg.HKEY_CURRENT_USER, "SOFTWARE\\" + key)):
        try:
            with winreg.OpenKey(root, path) as handle:
                if winreg.QueryValueEx(handle, "pv")[0] not in ("", "0.0.0.0"):
                    return True
        except OSError:
            pass
    return False


def lock_window(window):
    """The page can call into this program, so the window may only ever show our own page."""
    from System import Action  # .NET, which pywebview has already loaded

    def lock():
        view = window.native.browser.webview
        view.AllowExternalDrop = False  # a dropped file or link would open in the window
        own = str(view.Source).split("#")[0]

        def guard(sender, args):
            if str(args.Uri).split("#")[0] != own:
                args.Cancel = True
        view.NavigationStarting += guard

    window.native.Invoke(Action(lock))


def check_speech(recording, report):
    """For testing a built copy: do both recognizers load and work? Opens no window or microphone."""
    with open(report, "w", encoding="utf-8") as out:
        try:
            import wave
            _, folder = voice.load_model()
            ear = voice.secondtry.load()
            with wave.open(recording) as sound:
                heard = ear.write(sound.readframes(sound.getnframes()), "")
            out.write(f"ok\n{folder}\nWhisper heard: {heard}\n")
        except Exception:
            out.write(traceback.format_exc())


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "--check-speech":
        return check_speech(sys.argv[2], sys.argv[3])
    # One copy only: two would fight over the microphone and the port.
    ctypes.windll.kernel32.CreateMutexW(None, False, "V2OSC-single-instance")
    if ctypes.windll.kernel32.GetLastError() == 183:
        ctypes.windll.user32.MessageBoxW(None, "V2OSC is already open.", "V2OSC", 0x40)
        return
    # Its own taskbar entry, rather than being grouped under Python.
    ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("V2OSC")
    if not webview2_installed():
        ctypes.windll.user32.MessageBoxW(None, "V2OSC needs Microsoft's WebView2 Runtime. Install it from "
                                         "developer.microsoft.com/microsoft-edge/webview2 and open V2OSC again.",
                                         "V2OSC", 0x30)
        return
    core = core_module.Core()
    core.start()
    core.sound = sounds.Player(core)
    core.sound.start()
    voice.Voice(core).start()
    window = webview.create_window("V2OSC", os.path.join(ROOT, "ui", "index.html"),
                                   js_api=Api(core), width=1060, height=740,
                                   min_size=(560, 520), background_color="#111113")
    window.events.shown += set_window_icon
    window.events.loaded += lambda: lock_window(window)
    window.events.closed += vrchat.pacer.closing.set  # or queued pictures keep us running
    webview.start(gui="edgechromium")


if __name__ == "__main__":
    try:
        main()
    except Exception:
        # There is no console when started from the shortcut, so record and show it.
        details = traceback.format_exc()
        os.makedirs(core_module.DATA, exist_ok=True)
        with open(os.path.join(core_module.DATA, "error.log"), "w", encoding="utf-8") as handle:
            handle.write(details)
        ctypes.windll.user32.MessageBoxW(None, details[-900:], "V2OSC failed to start", 0x10)
        sys.exit(1)
