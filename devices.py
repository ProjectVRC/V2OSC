"""What Windows is using as its default microphone and output, right now.

sounddevice (PortAudio) only looks once, when the app starts, so it can't be asked.
"""
import ctypes
from ctypes import wintypes

import sounddevice

# Windows' old sound system: "whichever device you'd pick", and the question of which that is.
WAVE_MAPPER = 0xFFFFFFFF
PREFERRED_GET = 0x2015


class _Caps(ctypes.Structure):
    _fields_ = [("maker", wintypes.WORD), ("product", wintypes.WORD), ("driver", wintypes.UINT),
                ("name", wintypes.WCHAR * 32), ("formats", wintypes.DWORD), ("channels", wintypes.WORD),
                ("reserved", wintypes.WORD), ("support", wintypes.DWORD)]


def windows_default(kind):
    """The name of the default "input" or "output", or "" if there's none.

    Cut off at 31 characters, the same as the names in the app's lists.
    """
    winmm = ctypes.WinDLL("winmm")
    message, describe = ((winmm.waveInMessage, winmm.waveInGetDevCapsW) if kind == "input"
                         else (winmm.waveOutMessage, winmm.waveOutGetDevCapsW))
    message.argtypes = [ctypes.c_void_p, wintypes.UINT, ctypes.c_void_p, ctypes.c_void_p]
    describe.argtypes = [ctypes.c_size_t, ctypes.c_void_p, wintypes.UINT]
    device, flags, caps = wintypes.DWORD(), wintypes.DWORD(), _Caps()
    if message(WAVE_MAPPER, PREFERRED_GET, ctypes.byref(device), ctypes.byref(flags)):
        return ""
    if device.value == WAVE_MAPPER or describe(device.value, ctypes.byref(caps), ctypes.sizeof(caps)):
        return ""
    return caps.name


def mapper(kind):
    """sounddevice's number for Windows' "Sound Mapper", which opens whatever the
    default is at that moment. None if there's no such thing (use the usual default)."""
    try:
        host = sounddevice.query_hostapis(sounddevice.default.hostapi)
        if host["name"] != "MME":
            return None
        for index in host["devices"]:  # Windows lists the mapper first
            if sounddevice.query_devices(index)[f"max_{kind}_channels"] > 0:
                return index
    except (sounddevice.PortAudioError, ValueError):
        pass  # opening the stream will say what's wrong
    return None
