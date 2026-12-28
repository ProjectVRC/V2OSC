"""Offline speech recognition, limited to the current avatar's sentences."""
import collections
import json
import os
import queue
import threading
import time

import sounddevice
import vosk

import devices
import names
import secondtry

ROOT = os.path.dirname(os.path.abspath(__file__))
MODELS = ("vosk-model-en-us-0.22-lgraph", "vosk-model-small-en-us-0.15")
MIN_CONFIDENCE = 0.6
KEPT = 40  # pieces of audio kept for a second try: ten seconds


def load_model():
    vosk.SetLogLevel(-1)
    for folder in MODELS:
        path = os.path.join(ROOT, "model", folder)
        if os.path.isdir(path):
            return vosk.Model(path), folder
    raise RuntimeError("No speech model in the model folder")


def split_vocabulary(model, phrases):
    """Drop sentences containing words the model can't recognise."""
    unknown, usable, checked = set(), [], {}
    for phrase in phrases:
        ok = True
        for word in phrase.split():
            if word not in checked:
                checked[word] = model.vosk_model_find_word(word) >= 0
            if not checked[word]:
                unknown.add(word)
                ok = False
        if ok:
            usable.append(phrase)
    return usable, sorted(unknown)


def recognizer(model, phrases, rate):
    rec = vosk.KaldiRecognizer(model, rate, json.dumps(phrases + ["[unk]"]))
    rec.SetWords(True)
    return rec


def text_of(result_json):
    """The sentence, or '' if the recognizer wasn't sure enough."""
    result = json.loads(result_json)
    words = result.get("result", [])
    if not words or any(w["word"] == "[unk]" for w in words):
        return ""
    if sum(w["conf"] for w in words) / len(words) < MIN_CONFIDENCE:
        return ""
    return result.get("text", "")


def missed(result_json, wake):
    """True if it opened with your wake word and then said more. Only asked
    about sentences text_of turned down."""
    words = json.loads(result_json).get("result", [])
    start = wake.split()
    opening = words[:len(start)]
    return (bool(start) and len(words) > len(start)
            and [w["word"] for w in opening] == start
            and all(w["conf"] >= MIN_CONFIDENCE for w in opening))


def woke_at(result_json, wake):
    """When your wake word was said, if more followed it: (seconds into the stream,
    whether it opened a new phrase). None if it wasn't heard clearly."""
    words = json.loads(result_json).get("result", [])
    start = wake.split()
    for i in range(len(words) - len(start)):
        here = words[i:i + len(start)]
        if start and [w["word"] for w in here] == start and all(w["conf"] >= MIN_CONFIDENCE for w in here):
            begins = here[0].get("start", 0.0)
            return begins, i > 0 and begins - words[i - 1].get("end", begins) >= 0.4
    return None


def microphones():
    try:
        host = sounddevice.query_hostapis(sounddevice.default.hostapi)
        found = [sounddevice.query_devices(i) for i in host["devices"]]
    except (sounddevice.PortAudioError, ValueError):
        return []
    return [d["name"] for d in found if d["max_input_channels"] > 0]


def default_microphone():
    """What "System default" means right now, or "" if there's no microphone."""
    name = devices.windows_default("input")
    if name:
        return name
    try:
        return sounddevice.query_devices(kind="input")["name"]
    except (sounddevice.PortAudioError, ValueError):
        return ""


def _device(name):
    if not name:
        return devices.mapper("input")  # the system default, as it is now
    for index, device in enumerate(sounddevice.query_devices()):
        if device["name"] == name and device["max_input_channels"] > 0:
            return index
    # Never listen on a different microphone from the one you chose.
    raise RuntimeError(f"{name} isn't connected. Pick another on the Audio page.")


class Voice(threading.Thread):
    def __init__(self, core):
        super().__init__(daemon=True)
        self.core = core
        self.broken = False  # so a lost microphone is announced once, not every retry
        self.began = None    # when the sentence being heard started
        self.ear = None      # Whisper, only while the second try is switched on
        self.ear_failed = False
        self.rec, self.fed = None, 0  # the recognizer, and how much sound it has had
        self.audio = collections.deque(maxlen=KEPT)  # the latest of that sound
        self.sentences = (None, frozenset())  # what can be said, and for which version

    def run(self):
        try:
            self.core.status["mic"] = "Loading speech model"
            model, _ = load_model()
            self.core.word_check = lambda word: model.vosk_model_find_word(word) >= 0
        except Exception as error:
            self.core.status["mic"] = f"Speech model failed: {error}"
            self.core.chime("error")
            return
        while True:
            if not self.core.settings["listening"]:  # paused: the microphone stays closed
                self.core.status["mic"] = "ok"
                time.sleep(0.2)
                continue
            try:
                self.listen(model)
                self.audio.clear()  # paused, or changing microphone
            except Exception as error:  # unplugged mic and the like
                self.audio.clear()
                self.core.status["mic"] = f"Microphone problem: {error}"
                if not self.broken:
                    self.broken = True
                    self.core.chime("error")
                time.sleep(3)

    def listen(self, model):
        rate = 16000
        audio = queue.Queue(maxsize=50)

        def capture(data, frames, when, status):
            try:
                audio.put_nowait(bytes(data))
            except queue.Full:
                pass

        mic = self.core.settings["mic"]
        # On "System default", start over when Windows' default moves.
        default, looked = "" if mic else devices.windows_default("input"), time.monotonic()
        self.audio.clear()
        with sounddevice.RawInputStream(samplerate=rate, blocksize=4000, dtype="int16",
                                        channels=1, device=_device(mic), callback=capture):
            version, rec = None, None
            while self.core.settings["mic"] == mic and self.core.settings["listening"]:
                if not mic and time.monotonic() - looked > 2:
                    looked = time.monotonic()
                    if devices.windows_default("input") != default:
                        return  # run() opens the new one
                self.prepare_ear()
                if version != self.core.version:
                    with self.core.lock:
                        version, wanted = self.core.version, self.core.vocabulary()
                    phrases, unknown = split_vocabulary(model, wanted)
                    self.core.status["warn"] = unknown
                    rec = recognizer(model, phrases, rate)
                    self.began = None
                    self.core.status["mic"] = "ok"
                    self.broken = False
                    while not audio.empty():  # drop sound recorded before the change
                        audio.get_nowait()
                try:
                    chunk = audio.get(timeout=1)
                except queue.Empty:
                    continue
                self.feed(rec, chunk, version)

    def prepare_ear(self):
        """Load Whisper when the second try is switched on, and let it go when it's off."""
        if not self.core.settings["whisper"]:
            self.ear, self.ear_failed = None, False
            self.core.status["whisper"] = ""
        elif self.ear is None and not self.ear_failed:
            self.core.status["whisper"] = "Loading Whisper\u2026"
            try:
                self.ear = secondtry.load()
                self.core.status["whisper"] = ""
            except Exception as error:  # voice carries on without it
                self.ear_failed = True
                self.core.status["whisper"] = f"Whisper couldn't start: {error}"

    def makes_sense(self, heard, version):
        """Vosk can string words from different commands into a sentence that is none of them."""
        if self.sentences[0] != version:
            with self.core.lock:
                self.sentences = (version, frozenset(self.core.vocabulary()))
        return heard in self.sentences[1]

    def second_try(self, result, version):
        """Vosk wasn't sure. True if Whisper made a command of it."""
        if self.ear is None or not self.core.settings["whisper"]:
            return False
        wake = names.spoken(self.core.settings["wake"])
        found = woke_at(result, wake)
        if found is None:
            return False  # Whisper only hears what followed your wake word
        begins, fresh = found
        sound = b"".join(self.audio)
        if fresh:  # after a pause, so what came before was someone else: leave it out
            back = self.fed - int((begins - 0.2) * 16000)
            sound = sound[-2 * back:] if 0 < 2 * back < len(sound) else sound
        with self.core.lock:
            if version != self.core.version:
                return False
            start = wake + " "
            phrases = {p[len(start):] for p in self.core.vocabulary() if p.startswith(start)}
        try:
            rest = self.ear.command(sound, wake, phrases, json.loads(result).get("text", ""))
        except Exception as error:
            self.core.status["whisper"] = f"Whisper stopped working: {error}"
            self.ear, self.ear_failed = None, True
            return False
        if not rest:
            return False
        with self.core.lock:
            if not self.core.settings["whisper"]:
                return False  # switched off while it was listening
            before = self.core.log[0] if self.core.log else None
            self.core.hear(start + rest, version, self.began)
            latest = self.core.log[0] if self.core.log else None
            if latest is not None and latest is not before and latest.get("said"):
                latest["said"] += " (second try)"  # so you can tell what Whisper saved
        return True

    def feed(self, rec, chunk, version):
        """Take in one piece of audio."""
        if rec is not self.rec:  # a new recognizer counts its time from nothing
            self.rec, self.fed = rec, 0
            self.audio.clear()
        self.fed += len(chunk) // 2
        if self.ear is None:
            self.audio.clear()  # no sound is kept unless Whisper is there to use it
        else:
            self.audio.append(chunk)
        if rec.AcceptWaveform(chunk):
            result = rec.Result()
            heard = text_of(result)
            if heard and (self.ear is None or self.makes_sense(heard, version)):
                self.core.hear(heard, version, self.began)
            elif not self.second_try(result, version):
                if heard:
                    self.core.hear(heard, version, self.began)
                elif missed(result, names.spoken(self.core.settings["wake"])):
                    self.core.missed(version)
            self.audio.clear()
            self.began = None
        elif self.began is None and json.loads(rec.PartialResult()).get("partial"):
            self.began = time.time() - 0.5  # it takes about that long to notice
        self.core.tick(speaking=self.began is not None)
