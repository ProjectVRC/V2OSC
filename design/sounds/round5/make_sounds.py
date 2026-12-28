"""Render stereo previews, or run python make_sounds.py --set P1 --rate 48000 --out chosen."""

import argparse
import math
import struct
import wave
from dataclasses import dataclass
from pathlib import Path

HERE = Path(__file__).resolve().parent


@dataclass(frozen=True)
class Voice:
    name: str
    description: str
    base_hz: int
    fade_in: float   # milliseconds
    fade_out: int
    duty: float  # fraction of each period spent high
    # Signed side gains for the first three nonzero overtones. Alternate
    # the sign of the last gain for each higher overtone.
    spread: tuple[float, float, float]


SETS = {
    "P1": Voice("Soft square", "A fuller, lower pulse with a clear edge.",
                372, 6.5, 10, .50, (.31, -.65, .46)),
    "P2": Voice("Short pulse", "A higher, narrower pulse with a quicker start.",
                468, 5.5, 9, .36, (.28, .40, -.48)),
}

# Each note is (silence before it in ms, length in ms, semitones from base).
# The beat and contour identify the result even when listening to a new set.
GESTURES = {
    "Heard":    [(0, 138, 5)],
    "Done":     [(0, 78, 0), (30, 118, 5)],
    "Not done": [(0, 135, 2), (46, 84, -5)],
    "Error":    [(0, 75, 0), (34, 75, 0), (34, 99, -3)],
}


def filename(label, event):
    name = f"{SETS[label].name}_{event}".lower().replace(" ", "_")
    return f"{label}_{name}.wav"


def frames(ms, rate):
    return round(ms * rate / 1000)


def fade(i, length):
    """Half a cosine from silence to full level, flat at both ends."""
    if i >= length:
        return 1.0
    return .5 - .5 * math.cos(math.pi * i / length)


def spectrum(voice, hz, rate):
    """Cosine series of a centered, DC-free pulse. Never sample a hard edge."""
    # Keep the body through 1.8 kHz, then taper the top smoothly. Use Hz,
    # not a fixed harmonic count, so high notes don't get disproportionately
    # sharp. Leave room below Nyquist for the amplitude envelope.
    limit = min(6600, .4 * rate)
    width = math.pi * voice.duty
    for n in range(1, math.ceil(limit / hz)):
        freq = n * hz
        amp = math.sin(n * width) / (n * math.sin(width))
        if abs(amp) < 1e-10:  # e.g. all even harmonics of the square
            continue
        # A small, sustained lift above the fundamental, no attack transient.
        lift = 1 if n == 1 else 1.13
        yield freq, amp * lift * fade(limit - freq, limit - 1800)


def note(voice, hz, count, rate, level):
    partials = list(spectrum(voice, hz, rate))
    # Cosine mid plus/minus sine side shifts phase equally in opposite
    # directions without changing pitch or favoring one ear. Leave the
    # fundamental alone. Spread signs balance the stronger overtones.
    first, second, higher = voice.spread
    sides = []
    for j, (freq, amp) in enumerate(partials[1:]):
        width = (first, second)[j] if j < 2 else higher * (-1)**j
        sides.append((freq, amp * width))
    # Meter only: give bass less weight and count upper mids more heavily
    # (up to +3 dB). Adjust the whole note, never compress the onset.
    power = sum(.5 * amp**2 * (1 + 1 / (1 + (1650 / freq)**2))
                / (1 + (350 / freq)**2) for freq, amp in partials)
    gain = level / math.sqrt(power)
    attack = frames(voice.fade_in, rate)
    release = frames(voice.fade_out, rate)
    for i in range(count):
        phase = math.tau * i / rate
        mid = sum(amp * math.cos(freq * phase) for freq, amp in partials)
        side = sum(amp * math.sin(freq * phase) for freq, amp in sides)
        scale = gain * fade(i, attack) * fade(count - 1 - i, release)
        # Quantize before matrixing so (L + R) / 2 recovers round 4 exactly.
        m, s = round(scale * mid * 32767), round(scale * side * 32767)
        yield m + s, m - s


def render(label, event, rate):
    voice = SETS[label]
    notes = GESTURES[event]
    # A raised-cosine ramp has 3/8 the energy of a steady tone. Partially
    # compensate for total sounding time so the triple cue stays comfortable.
    ramp_ms = voice.fade_in + voice.fade_out
    active_ms = sum(length - .625 * ramp_ms for _, length, _ in notes)
    level = .074 * (150 / active_ms) ** .25
    samples = []
    elapsed = 0
    for gap, length, semitones in notes:
        elapsed += gap
        samples.extend([(0, 0)] * (frames(elapsed, rate) - len(samples)))
        elapsed += length
        count = frames(elapsed, rate) - len(samples)
        hz = voice.base_hz * 2 ** (semitones / 12)
        samples.extend(note(voice, hz, count, rate, level))
    pcm = [value for pair in samples for value in pair]
    if max(map(abs, pcm)) > .45 * 32767:
        raise ValueError(f"Insufficient peak headroom for {label} {event}")
    return pcm


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rate", type=int, default=48000, help="Sample rate in Hz")
    parser.add_argument("--out", type=Path, default=HERE / "wav")
    parser.add_argument("--set", choices=SETS, dest="label", help="Render only this set")
    args = parser.parse_args()
    if args.rate < 16000:
        parser.error("Use a sample rate of at least 16000 Hz")
    args.out.mkdir(parents=True, exist_ok=True)
    for label in [args.label] if args.label else SETS:
        for event in GESTURES:
            pcm = render(label, event, args.rate)
            with wave.open(str(args.out / filename(label, event)), "wb") as out:
                out.setparams((2, 2, args.rate, 0, "NONE", ""))
                out.writeframes(struct.pack(f"<{len(pcm)}h", *pcm))


if __name__ == "__main__":
    main()
