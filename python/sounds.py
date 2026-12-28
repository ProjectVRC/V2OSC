"""The feedback sounds (assets/sounds), played on the output you pick."""
import array
import os
import queue
import threading
import wave

import sounddevice

import devices

ROOT = os.path.dirname(os.path.abspath(__file__))
FOLDER = os.path.join(ROOT, "assets", "sounds")
NAMES = ("heard", "asleep", "done", "failed", "error")
LOUDEST = 4.0  # at volume 100; the files peak near 0.13, so this can't clip


def speakers():
    try:
        host = sounddevice.query_hostapis(sounddevice.default.hostapi)
        mapper = devices.mapper("output")  # that one is "System default"
        found = [sounddevice.query_devices(i) for i in host["devices"] if i != mapper]
    except (sounddevice.PortAudioError, ValueError):
        return []
    return [d["name"] for d in found if d["max_output_channels"] > 0]


def default_speaker():
    """What "System default" means right now, or "" if there's no output."""
    name = devices.windows_default("output")
    if name:
        return name
    try:
        return sounddevice.query_devices(kind="output")["name"]
    except (sounddevice.PortAudioError, ValueError):
        return ""


def _device(name):
    if not name:
        # Follows Windows when something like SteamVR moves the default.
        return devices.mapper("output")
    for index, device in enumerate(sounddevice.query_devices()):
        if device["name"] == name and device["max_output_channels"] > 0:
            return index
    # Never play somewhere other than the output you chose.
    raise RuntimeError(f"{name} isn't connected. Pick another output.")


def load(name, volume):
    """(samples, rate, channels) of one sound at a volume of 0 to 100."""
    with wave.open(os.path.join(FOLDER, name + ".wav"), "rb") as handle:
        rate, channels = handle.getframerate(), handle.getnchannels()
        data = array.array("h", handle.readframes(handle.getnframes()))
    gain = LOUDEST * min(max(volume, 0), 100) / 100
    loud = array.array("h", (max(-32768, min(32767, round(s * gain))) for s in data))
    # Some outputs swallow the first few milliseconds while they wake up.
    quiet = array.array("h", [0]) * (rate * 40 // 1000 * channels)
    return quiet + loud + quiet, rate, channels


class Player(threading.Thread):
    """Plays one at a time, off to the side, so a command never waits for its sound."""

    def __init__(self, core):
        super().__init__(daemon=True)
        self.core = core
        self.waiting = queue.Queue(maxsize=3)

    def __call__(self, name):
        try:
            self.waiting.put_nowait(name)
        except queue.Full:
            pass  # a late sound would only be confusing

    def run(self):
        while True:
            self.play(self.waiting.get())

    def play(self, name):
        try:
            data, rate, channels = load(name, self.core.settings["volume"])
            with sounddevice.RawOutputStream(samplerate=rate, channels=channels, dtype="int16",
                                             device=_device(self.core.settings["speaker"])) as stream:
                stream.write(data.tobytes())
            self.core.status["sound"] = ""
        except Exception as error:  # unplugged headset and the like
            self.core.status["sound"] = f"Sound problem: {error}"
