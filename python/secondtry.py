"""A second listen with Whisper, for when Vosk heard your wake word but isn't sure of the rest.

Vosk can only answer with one of your sentences. Whisper writes down whatever it hears, so what it
writes is matched against your sentences here, and anything that isn't clearly one of them is dropped.
"""
import difflib
import os
import re
import sys
import types

import commands
import names

ROOT = os.path.dirname(os.path.abspath(__file__))
MODEL = os.path.join(ROOT, "model", "faster-whisper-base.en")
FILES = ("model.bin", "config.json", "tokenizer.json", "vocabulary.txt")
CLOSE = 0.86  # how alike a near miss must be: "unlock" and "lock" are only 0.8
NUMBERS = {w for said in names.number_words() for w in said.split()} | {"oh", "point"}


def load():
    """The model, ready to use. Only reads the files in the model folder: nothing is downloaded."""
    # Short of a file, faster-whisper would go looking for it online.
    if not all(os.path.isfile(os.path.join(MODEL, name)) for name in FILES):
        raise RuntimeError("the Whisper model is missing from the model folder")
    # faster-whisper loads "av" to read sound files, which we never do. Standing in an empty
    # one keeps its large video libraries out of the program.
    sys.modules.setdefault("av", types.ModuleType("av"))
    import numpy
    from faster_whisper import WhisperModel
    threads = min(4, max(1, (os.cpu_count() or 2) // 2))  # leave the rest to the game
    ear = Ear(WhisperModel(MODEL, device="cpu", compute_type="int8", cpu_threads=threads), numpy)
    ear.write(bytes(32000), "")  # the first go is slow; get it over with now
    return ear


class Ear:
    def __init__(self, model, numpy):
        self.model, self.numpy = model, numpy

    def write(self, pcm, hint):
        """What Whisper makes of 16 kHz sound, or '' if it isn't sure of it."""
        sound = self.numpy.frombuffer(pcm, self.numpy.int16).astype(self.numpy.float32) / 32768
        parts, _ = self.model.transcribe(sound, language="en", beam_size=1, temperature=0.0,
                                         without_timestamps=True, condition_on_previous_text=False,
                                         hotwords=hint or None)
        return " ".join(p.text.strip() for p in parts if p.avg_logprob > -1.0)

    def command(self, pcm, wake, phrases, rough=""):
        """The command that followed the wake word, or ''. phrases are without the wake word."""
        return match(self.write(pcm, hint(wake, phrases, rough)), wake, phrases)


def hint(wake, phrases, rough=""):
    """Words to expect. Only about fifty names fit, so those like what Vosk heard go first."""
    heard = set(rough.split()) - {"[unk]", *names.spoken(wake).split()}
    families = {}  # "size one meter", "size two meters" and hundreds like them are all "size"
    for name in commands.clashing_names(phrases):  # "glasses on" and "glasses off" are both "glasses"
        stem = " ".join(w for w in name.split() if w not in NUMBERS | {"meter", "meters", "and", "a", "half"})
        families.setdefault(stem or name, []).append(name)
    said = [n for stem, members in families.items() for n in ([stem] if len(members) > 4 else members)]
    said.sort(key=lambda name: not heard & set(name.split()))  # keeps a-z order otherwise
    return ", ".join([wake, *said[:80]])


def plain(text):
    """'Tone to 50%.' and 'set tone fifty percent' come out the same."""
    words = list(text)
    if words[:1] == ["set"]:
        words = words[1:]
    if words[-1:] == ["percent"]:
        words = words[:-1]
    # A "to" at the very end is how "two" can sound, so that one stays.
    return [w for i, w in enumerate(words) if w != "to" or i == len(words) - 1]


def digits(text):
    """Sizes: Whisper writes 1.78 or 178 where the sentence is 'one seventy eight'."""
    def split(found):
        whole, part = found[1], found[2]
        if whole == "0":
            return f"0 point {' '.join(part)}"
        if len(part) == 1:
            return f"{whole} point {part}"
        return f"{whole} oh {part[1]}" if part[0] == "0" else f"{whole} {part}"
    text = text.replace("%", " percent ")
    text = re.sub(r"(?<![\w.])\.(?=\d)", "0.", text)  # ".25" is a quarter, not twenty five
    text = re.sub(r"\b(\d)\.(\d\d?)\b", split, text)
    return re.sub(r"\b(1)(0[1-9]|[1-9]\d)\b", split, text)


def opposite(a, b):
    """Close in spelling, different in meaning."""
    return ([w for w in a if w in NUMBERS] != [w for w in b if w in NUMBERS]
            or any(w in a[-1:] + b[-1:] and a[-1:] != b[-1:] for w in ("on", "off", "max"))
            or sum(w.startswith("un") for w in a) != sum(w.startswith("un") for w in b))


def ratio(a, b):
    return difflib.SequenceMatcher(None, a, b).ratio()


def after_wake(words, start):
    """What followed the wake word, or nothing if the words don't open with it."""
    wake, best, cut = "".join(start), 0.0, 0
    for size in (len(start), len(start) + 1, len(start) - 1):
        if 0 < size < len(words):
            said = "".join(words[:size])
            alike = ratio(said, wake)
            # "Core tana" is the wake word in two pieces. "My computer" is not: it must be
            # very close and start the same way, or a word of talk gets swallowed.
            enough = alike >= 0.7 if size == len(start) else alike >= 0.8 and said[:2] == wake[:2]
            if enough and alike > best:
                best, cut = alike, size
    return words[cut:] if cut else []


def near(said, meant):
    """The same words, give or take some spelling. Never an extra or missing word: that
    is how "don't take a photo" or a mumbled "glasses of" would turn into a command."""
    return (len(said) == len(meant) and not opposite(said, meant)
            and all(ratio(a, b) >= 0.7 for a, b in zip(said, meant)))


def match(text, wake, phrases):
    rest = after_wake(names.spoken(digits(text)).split(), names.spoken(wake).split())
    if not rest:
        return ""  # it has to open with your wake word
    if " ".join(rest) in phrases:
        return " ".join(rest)
    rest = plain(rest)
    # Sentences by their letters, then by their words. "tone to fifty" and "set tone fifty
    # percent" share both; "eye liner" and "eyeliner" are two different things to say.
    known = {}
    for phrase in sorted(phrases):
        words = plain(phrase.split())
        known.setdefault("".join(words), {}).setdefault(tuple(words), phrase)
    wanted = "".join(rest)
    if wanted in known:  # the same letters: "rain bow" is "rainbow"
        same = known[wanted]
        return same.get(tuple(rest)) or (next(iter(same.values())) if len(same) == 1 else "")
    close = []
    for key in difflib.get_close_matches(wanted, known, n=6, cutoff=CLOSE):
        fits = [phrase for words, phrase in known[key].items() if near(rest, list(words))]
        if fits:
            close.append((ratio(wanted, key), fits[0] if len(known[key]) == 1 else ""))
    close.sort(reverse=True)
    if not close or (len(close) > 1 and close[0][0] - close[1][0] < 0.04):
        return ""  # could be either: do nothing rather than guess
    return close[0][1]
