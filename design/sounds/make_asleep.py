"""The "stopped listening" sound: P1's voice (round5), one low note.

"Heard" is one note 5 semitones up, so this is one note well below it.
"""
import struct
import sys
import wave
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / "round5"))
import make_sounds  # noqa: E402

make_sounds.GESTURES["Asleep"] = [(0, 150, -7)]
pcm = make_sounds.render("P1", "Asleep", 48000)
with wave.open(str(HERE.parent.parent / "assets" / "sounds" / "asleep.wav"), "wb") as out:
    out.setparams((2, 2, 48000, 0, "NONE", ""))
    out.writeframes(struct.pack(f"<{len(pcm)}h", *pcm))
