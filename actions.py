"""What VRChat itself can be told to do over OSC: camera, chatbox, size, mute and so on.

Nothing here depends on the avatar's toggles. Core calls in with its lock held.
"""
import math
import os
import threading
import time

import names

GROUPS = [  # key, title, on until you say otherwise
    ("camera", "Camera", True),
    ("chat", "Chatbox", True),
    ("size", "Avatar size", True),
    ("mute", "Mute and unmute", True),
    ("safe", "Safe mode", True),
    ("moves", "Jump, turn and quick menu", False),
]

# VRChat reports these about you. Each has a moment it starts and one it ends.
TRIGGERS = [("afk", "AFK", "You go AFK", "You come back"),
            ("sit", "Seated", "You sit down", "You stand up"),
            ("mute", "MuteSelf", "You mute", "You unmute")]
STATES = {"/avatar/parameters/" + state: state for _, state, _, _ in TRIGGERS}

MODE, ZOOM = "/usercamera/Mode", "/usercamera/Zoom"
ZOOM_RANGE, ZOOM_DEFAULT = (20, 150), 45
HEIGHT, ALLOWED = "/avatar/eyeheight", "/avatar/eyeheightscalingallowed"
HEIGHT_RANGE = (0.1, 100.0)  # what VRChat officially supports
CHAT_LENGTH, CHAT_LINES = 144, 9
CHAT_GAP = 1.5  # seconds: VRChat mutes a chatbox that is sent to too often
ANNOUNCE_ICON = "🤖"  # so nobody takes an announcement for something you typed
ANNOUNCE_GAP = 3   # seconds between announcements; the newest one wins
CHAT_HOLD = 10     # how long a message you sent yourself is left alone
HIDDEN_LINE = "Consider it done."  # what is announced when names are hidden
MUTE_WAIT = 4   # seconds to hear back before giving up on a mute or unmute
MUTE = "/avatar/parameters/MuteSelf"
# Closer than this is the same slider value: VRChat's numbers are a hair off ours.
SAME = 0.005
# Undo entries that are about VRChat itself, not the avatar's toggles.
GAME_STEPS = ("size", "camera", "mute", "chat", "cant")

# (action, argument, group, what you can say)
CAMERA_SWITCHES = [("LookAtMe", True, "look at me on"), ("LookAtMe", False, "look at me off"),
                   ("GreenScreen", True, "green screen on"), ("GreenScreen", False, "green screen off"),
                   ("RemotePlayer", True, "show players"), ("RemotePlayer", False, "hide players"),
                   ("SmoothMovement", True, "smooth camera on"), ("SmoothMovement", False, "smooth camera off"),
                   ("Lock", True, "lock camera"), ("Lock", False, "unlock camera")]
BUTTONS = {"panic": ("/input/PanicButton", "Safe mode"),
           "jump": ("/input/Jump", "Jump"),
           "left": ("/input/ComfortLeft", "Turn left"),
           "right": ("/input/ComfortRight", "Turn right"),
           "menu": ("/input/QuickMenuToggleLeft", "Quick menu")}
COMMANDS = [
    ("photo", None, "camera", ["take a photo", "take a picture"]),
    ("timed", None, "camera", ["timed photo", "take a timed photo"]),
    ("close", None, "camera", ["close camera"]),  # VRChat has no way to open it
    ("zoom_by", 15, "camera", ["zoom in"]),
    ("zoom_by", -15, "camera", ["zoom out"]),
    ("zoom", ZOOM_DEFAULT, "camera", ["reset zoom"]),
    ("zoom", ZOOM_RANGE[1], "camera", ["zoom max"]),
    *[("switch", (name, on), "camera", [said]) for name, on, said in CAMERA_SWITCHES],
    ("grow", 1.25, "size", ["get bigger"]),
    ("grow", 0.8, "size", ["get smaller"]),
    ("normal", None, "size", ["reset size"]),
    ("mute", True, "mute", ["mute"]),
    ("mute", False, "mute", ["unmute"]),
    ("button", "panic", "safe", ["panic", "safe mode"]),
    ("button", "jump", "moves", ["jump"]),
    ("button", "left", "moves", ["turn left"]),
    ("button", "right", "moves", ["turn right"]),
    ("button", "menu", "moves", ["quick menu"]),
]


# Value -> the one plain way to say it: fifty, not "half".
NUMBER_WORDS = {value: word for word, value in names.number_words().items()
                if word not in ("half", "full", "hundred", "a hundred")}


def heights():
    """Spoken height -> metres: "one seventy eight", "one point five", "twenty"."""
    ones = names.ONES
    found = {"half a": 0.5}
    for whole in range(10):
        if whole:
            found[ones[whole]] = float(whole)
            found[f"{ones[whole]} and a half"] = whole + 0.5
        for tenth in range(1, 10):
            found[f"{ones[whole]} point {ones[tenth]}"] = whole + tenth / 10
            if not whole:
                found[f"point {ones[tenth]}"] = tenth / 10
        # Two decimal places: "one point seven eight".
        for tenth in range(10):
            for hundredth in range(1, 10):
                found[f"{ones[whole]} point {ones[tenth]} {ones[hundredth]}"] = (
                    whole + (10 * tenth + hundredth) / 100)
        # The way heights are usually said: "one seventy eight" and "one oh five".
        if whole:
            for hundredths in range(10, 100):
                found[f"{ones[whole]} {NUMBER_WORDS[hundredths]}"] = whole + hundredths / 100
            for hundredths in range(1, 10):
                found[f"{ones[whole]} oh {ones[hundredths]}"] = whole + hundredths / 100
    for metres in (10, 12, 15, 20, 25, 30, 50, 100):
        found[NUMBER_WORDS[metres]] = float(metres)
    return found


def _number_phrases():
    """Camera zoom and avatar height, which take a number."""
    for value in range(ZOOM_RANGE[0], 101):
        yield f"zoom {NUMBER_WORDS[value]}", "camera", ("zoom", value)
    for said, metres in heights().items():
        if said == "half a":
            yield "size half a meter", "size", ("size", metres)
            continue
        yield f"size {said}", "size", ("size", metres)
        yield f"size {said} {'meter' if said == 'one' else 'meters'}", "size", ("size", metres)


NUMBER_PHRASES = list(_number_phrases())
# For the window's buttons, which work whether or not voice is switched on for them.
EVERY_PHRASE = {phrase: (action, argument)
                for action, argument, _, said in COMMANDS for phrase in said}
EVERY_PHRASE["clear chatbox"] = ("clear", None)


def clean_chat(text):
    """The text as VRChat will accept it: 144 characters on up to 9 lines."""
    text = str(text).replace("\r\n", "\n").replace("\r", "\n")
    text = "".join(c for c in text if c == "\n" or c.isprintable())
    return "\n".join(text.split("\n")[:CHAT_LINES])[:CHAT_LENGTH].strip()


def clean_height(value):
    """Your default height in metres, or None for "none set"."""
    if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value):
        return None
    return float(min(HEIGHT_RANGE[1], max(HEIGHT_RANGE[0], value)))


def clean_announce(saved):
    saved = saved if isinstance(saved, dict) else {}
    nickname = saved.get("nickname") if isinstance(saved.get("nickname"), str) else ""
    return {"on": saved.get("on") is True, "hide": saved.get("hide") is True,
            "nickname": " ".join(clean_chat(nickname).split())[:30]}


def announcement(result):
    """An Activity line as others should read it: "Glasses \u2192 On" is "Glasses on"."""
    asked = "Asked VRChat to switch to "
    if result.startswith(asked):
        return "Switching to " + result[len(asked):]
    before, arrow, after = result.rpartition(" \u2192 ")
    if not arrow:
        return result
    if before.startswith("Preset "):
        return before
    if before == "Undo":
        return "Undid " + after
    return f"{before} {after.lower() if after in ('On', 'Off') else after}"


def clean_settings(saved):
    """extras.json with anything malformed replaced by the default."""
    saved = saved if isinstance(saved, dict) else {}
    groups = saved.get("groups") if isinstance(saved.get("groups"), dict) else {}
    auto = saved.get("auto") if isinstance(saved.get("auto"), dict) else {}
    chat = []
    for row in saved.get("chat") if isinstance(saved.get("chat"), list) else []:
        if isinstance(row, dict) and isinstance(row.get("say"), str) and isinstance(row.get("text"), str):
            say, text = row["say"].strip()[:60], clean_chat(row["text"])
            if say or text:
                chat.append({"say": say, "text": text})
    rules = {}
    for key, *_ in TRIGGERS:
        rule = auto.get(key) if isinstance(auto.get(key), dict) else {}
        start, end = rule.get("start"), rule.get("end")
        rules[key] = {"start": start if isinstance(start, str) else "",
                      "end": end if isinstance(end, str) else "",
                      "restore": rule.get("restore") is True}
    return {"groups": {key: groups[key] if isinstance(groups.get(key), bool) else default
                       for key, _, default in GROUPS},
            "chat": chat, "sound": saved.get("sound") is not False, "auto": rules,
            "announce": clean_announce(saved.get("announce")), "height": clean_height(saved.get("height"))}


def _later(delay, action):
    timer = threading.Timer(delay, action)
    timer.daemon = True
    timer.start()


class Game:
    def __init__(self, core, load, save):
        self.core = core
        self.save_file = save
        self.path = os.path.join(core.data, "extras.json")
        self.settings = clean_settings(load(self.path, {}))
        self.later = _later
        self.clock = time.monotonic
        self.camera = {}       # camera address -> last value, whatever avatar you wear
        self.states = {}       # "AFK" -> bool, kept across avatar switches
        self.seen = set()      # which states VRChat has reported for this avatar
        self.changing = None   # (wanted mute state, when), until VRChat reports it
        self.mute_heard = float("-inf")
        self.said_at = float("-inf")
        self.announced_at = float("-inf")
        self.next_line = None  # an announcement waiting its turn
        self.normal = None     # your height before the first voice resize
        self.memory = {}       # trigger -> what a preset changed, to put back

    def commit(self, **changes):
        """Use new settings only once they're on disk, so a failed save changes nothing."""
        candidate = clean_settings({**self.settings, **changes})
        self.save_file(self.path, candidate)
        self.settings = candidate

    def on(self, group):
        return self.settings["groups"][group]

    def new_avatar(self):
        """A switch or reload: heights and toggle values no longer mean anything."""
        self.normal = None
        self.memory = {}
        self.seen = set()

    def gone(self):
        """VRChat closed, so nothing it told us is true any more."""
        self.camera, self.states, self.changing = {}, {}, None
        self.new_avatar()
        self.next_line = None
        for address in (HEIGHT, ALLOWED):
            self.core.values.pop(address, None)
            self.core.stamps.pop(address, None)
        self.core.history[:] = [step for step in self.core.history if step[0] not in GAME_STEPS]
        self.core.watching = None

    # ---------- what can be said ----------
    def phrases(self):
        """phrase -> (action, argument), for the groups that are switched on."""
        found = {}
        for action, argument, group, said in COMMANDS:
            if self.on(group):
                found.update({phrase: (action, argument) for phrase in said})
        found.update({phrase: what for phrase, group, what in NUMBER_PHRASES if self.on(group)})
        if self.on("chat"):
            found["clear chatbox"] = ("clear", None)
            triggers = {}
            for row in self.settings["chat"]:
                said = self.trigger(row)
                if said and row["text"]:
                    triggers.setdefault(f"say {said}", set()).add(row["text"])
            # Two different messages on one phrase: say neither rather than guess.
            found.update({phrase: ("chat", texts.pop())
                          for phrase, texts in triggers.items() if len(texts) == 1})
        return found

    @staticmethod
    def trigger(row):
        return names.spoken(row["say"] or row["text"])

    # ---------- doing things ----------
    def do(self, action, argument=None):
        """Returns (worked, message for the Activity page)."""
        handlers = {"photo": self.photo, "timed": self.timed, "close": self.close_camera,
                    "zoom": self.zoom, "zoom_by": self.zoom_by, "switch": self.switch,
                    "size": self.size, "grow": self.grow, "normal": self.reset_size,
                    "mute": self.mute, "button": self.button, "chat": self.chat, "clear": self.clear}
        worked, message = handlers[action](argument)
        return worked, self.core.note(message)

    def send(self, address, value, kind):
        self.core.sender.send(address, value, kind)

    def press(self, address, kind):
        """A VRChat button: pressed, then let go a moment later so it registers."""
        off, pressed = (False, True) if kind == "Bool" else (0, 1)
        self.send(address, off, kind)
        self.send(address, pressed, kind)
        self.later(0.15, lambda: self.send(address, off, kind))

    def button(self, which):
        address, name = BUTTONS[which]
        self.press(address, "Int")
        self.remember(("cant", name.lower()))
        return True, name

    # undo
    def remember(self, step):
        """Note how "undo" would take back what you just did."""
        self.core.watching = None  # what follows isn't part of your last toggle
        self.core.history.append(step)
        del self.core.history[:-20]

    def undo(self, kind, what):
        """Returns (worked, message)."""
        if kind == "camera":
            self.set_camera(*what)
            return True, self.camera_words(what[0], what[1])
        if kind == "mute":
            return self.mute(what, undoable=False)
        if kind == "chat":
            return self.clear(None, undoable=False)
        if kind == "size":
            if what is None:
                return False, "Can't undo that: your size wasn't known beforehand"
            return self.size(what, undoable=False)
        return False, f"Can't undo {what}"

    # camera
    def take(self, address, name):
        self.press(address, "Bool")  # sent even if it looks closed, in case that's out of date
        self.remember(("cant", "a photo"))
        if self.camera.get(MODE) == 0:
            return False, "Your camera is closed. Open it in VRChat first: apps aren't allowed to"
        return True, name

    def photo(self, _):
        return self.take("/usercamera/Capture", "Camera \u2192 photo")

    def timed(self, _):
        return self.take("/usercamera/CaptureDelayed", "Camera \u2192 timed photo")

    def set_camera(self, address, value, kind):
        self.send(address, value, kind)
        self.camera[address] = value
        self.core.stamps[address] = self.clock()  # a poll asked before now is out of date

    def change_camera(self, address, value, kind, what):
        """Change a camera setting, noting what it was so "undo" can put it back."""
        old = self.camera.get(address)
        if old is None:
            self.remember(("cant", f"{what}: it wasn't known beforehand"))
        elif abs(float(old) - float(value)) > SAME:
            self.remember(("camera", (address, old, kind)))
        self.set_camera(address, value, kind)

    @staticmethod
    def camera_words(address, value):
        if address == ZOOM:
            return f"Camera zoom \u2192 {round(value, 1):g}"
        name = address.rsplit("/", 1)[1]
        said = next(said for n, state, said in CAMERA_SWITCHES if (n, state) == (name, bool(value)))
        return f"Camera \u2192 {said}"

    def close_camera(self, _):
        self.set_camera(MODE, 0, "Int")
        self.remember(("cant", "closing the camera: apps aren't allowed to open it"))
        return True, "Camera \u2192 closed"

    def zoom(self, value):
        value = float(min(ZOOM_RANGE[1], max(ZOOM_RANGE[0], value)))
        self.change_camera(ZOOM, value, "Float", "the zoom")
        return True, self.camera_words(ZOOM, value)

    def zoom_by(self, step):
        return self.zoom(self.camera.get(ZOOM, ZOOM_DEFAULT) + step)

    def switch(self, argument):
        name, on = argument
        address = "/usercamera/" + name
        self.change_camera(address, on, "Bool", "that camera setting")
        return True, self.camera_words(address, on)

    # size
    def height(self):
        value = self.core.values.get(HEIGHT)
        return float(value) if isinstance(value, (int, float)) and value > 0 else None

    def size(self, metres, undoable=True):
        if self.core.values.get(ALLOWED) is False:
            return False, "This world doesn't allow changing your size"
        metres = float(min(HEIGHT_RANGE[1], max(HEIGHT_RANGE[0], metres)))
        if not math.isfinite(metres):
            return False, "That isn't a size"
        current = self.height()
        if current is not None and self.normal is None:
            self.normal = current
        if undoable:  # None: "undo" then says so, rather than taking back something older
            self.remember(("size", current))
        self.send(HEIGHT, metres, "Float")
        self.core.values[HEIGHT] = metres
        self.core.stamps[HEIGHT] = self.clock()
        return True, f"Size \u2192 {round(metres, 2):g} m"

    def grow(self, factor):
        current = self.height()
        if current is None:
            return False, "VRChat hasn't said how tall you are yet. Say a size, like \u201csize two meters\u201d"
        return self.size(current * factor)

    def save_height(self, metres):
        """Set where "reset size" goes, and go there now. None forgets it."""
        height = clean_height(metres)
        try:
            self.commit(height=height)
        except OSError:
            return False, "Couldn't save that, so nothing has changed"
        if height is None:
            return True, "Default height cleared"
        worked, message = self.size(height)
        return worked, message if worked else f"Saved as your default. {message}"

    def reset_size(self, _):
        if self.settings["height"] is not None:
            return self.size(self.settings["height"])
        if self.normal is None:
            return False, "Your size hasn't been changed by voice on this avatar"
        return self.size(self.normal)

    # mute
    def mute(self, wanted, undoable=True):
        # One press at a time: a second one before VRChat answers would toggle straight back.
        if self.changing:
            when = self.changing[1]
            if self.clock() - when < MUTE_WAIT:
                return False, "Still waiting for VRChat to answer the last one"
            self.changing = None
            if self.mute_heard < when:  # no answer at all, so we no longer know
                self.states.pop("MuteSelf", None)
                self.seen.discard("MuteSelf")
        now = self.states.get("MuteSelf") if "MuteSelf" in self.seen else None
        if now is None:
            return False, "Can't tell if you're muted yet. Use your mute key once, then try again"
        if now == wanted:
            return False, "Already muted" if wanted else "Already unmuted"
        self.changing = (wanted, self.clock())
        self.core.stamps[MUTE] = self.clock()  # a poll asked before now is out of date
        self.core.awaiting[MUTE] = ("Mute" if wanted else "Unmute", self.clock() + MUTE_WAIT)
        self.press("/input/Voice", "Int")
        if undoable:
            self.remember(("mute", not wanted))
        return True, "Mute" if wanted else "Unmute"

    # chatbox
    def chat(self, text):
        text = clean_chat(text)
        if not text:
            return False, "There's nothing to send"
        if self.clock() - self.said_at < CHAT_GAP:
            return False, "Too soon after the last message, so it wasn't sent"
        self.said_at = self.clock()
        self.next_line = None  # your own message comes first
        self.send("/chatbox/input", (text, self.settings["sound"]), "Chat")
        self.remember(("chat", None))  # "undo" takes it down again
        return True, f"Chatbox \u2192 {text}"

    def private(self, rest):
        """Commands that aren't announced: chatbox ones, which would be covered up or
        put straight back, and panic, which is nobody else's business."""
        if rest == "undo":
            return bool(self.core.history) and self.core.history[-1][0] == "chat"
        action, argument = self.core.game_commands().get(rest, (None, None))
        return action in ("chat", "clear") or argument == "panic"

    def announce(self, result):
        """Tell people nearby what a voice command just did, if you've switched that on."""
        chosen = self.settings["announce"]
        now = self.clock()
        if not chosen["on"] or now - self.said_at < CHAT_HOLD:
            return
        wake = self.core.settings["wake"]
        name = chosen["nickname"] or wake[:1].upper() + wake[1:]
        waiting = self.next_line is not None
        self.next_line = clean_chat(
            f"{ANNOUNCE_ICON} {name} >> {HIDDEN_LINE if chosen['hide'] else announcement(result)}")
        wait = self.announced_at + ANNOUNCE_GAP - now
        if wait <= 0:
            self.show_line()
        elif not waiting:
            self.later(wait, self.show_line)

    def show_line(self):
        with self.core.lock:
            line, self.next_line = self.next_line, None
            if line and self.settings["announce"]["on"]:
                self.announced_at = self.clock()
                self.send("/chatbox/input", (line, False), "Chat")  # never with the ping

    def clear(self, _, undoable=True):
        self.next_line = None
        self.send("/chatbox/input", ("", False), "Chat")
        if undoable:
            self.remember(("cant", "clearing the chatbox"))
        return True, "Chatbox cleared"

    # ---------- what VRChat reports ----------
    def saw(self, address, value):
        """Take in a report. Returns (state, value) if it's something you just did."""
        if address.startswith("/usercamera/"):
            # A closed camera can report "NaN" for its zoom.
            if isinstance(value, (bool, int, float)) and math.isfinite(value):
                self.camera[address] = value
            return
        state = STATES.get(address)
        if not state:
            return
        value, before = bool(value), self.states.get(state)
        first = state not in self.seen
        self.states[state] = value
        self.seen.add(state)
        if state == "MuteSelf":
            self.mute_heard = self.clock()
            if self.changing and value == self.changing[0]:
                self.changing = None  # an older answer mustn't invite a second press
                self.core.awaiting.pop(MUTE, None)  # confirmed, so no "didn't respond"
        # The first report about an avatar is just how things are, as is anything while it loads.
        if not first and before != value and self.clock() - self.core.loaded_at > 3:
            return state, value

    def react(self, news):
        """Run the automatic presets for what you just did: endings first, in a fixed order."""
        order = [state for _, state, _, _ in TRIGGERS]
        for state, started in sorted(filter(None, news), key=lambda n: (n[1], order.index(n[0]))):
            self.automatic(state, started)

    def automatic(self, state, started):
        key, _, start, end = next(t for t in TRIGGERS if t[1] == state)
        rule = self.settings["auto"][key]
        when = start if started else end
        if started:
            self.memory.pop(key, None)
            if rule["start"]:
                self.run_preset(key, rule["start"], when)
        elif rule["restore"]:
            self.put_back(key, when)
        elif rule["end"]:
            self.run_preset(None, rule["end"], when)

    def forget(self, address):
        """You, or the avatar, changed this since: "put things back" leaves it alone."""
        for memory in self.memory.values():
            memory.pop(address, None)

    def changed(self, address, old, new):
        """VRChat reported a value. An echo of what we sent isn't a change."""
        if old is not None and abs(float(old) - float(new)) > SAME:
            self.forget(address)

    def send_preset(self, changes):
        self.core.watching = None  # what follows isn't part of your last command
        for control, value in changes:
            self.core.send(control, value, manual=False)

    def run_preset(self, remember_as, name, when):
        # By its exact name: "Outfit 2" and "Outfit two" sound alike but aren't the same preset.
        wanted = name.casefold()
        found = [p for p in self.core.presets if p["name"].casefold() == wanted]
        if len(found) != 1:
            if found:
                self.core.note(f"{when}: two presets are called {name}, so neither ran")
            return  # this avatar doesn't have it, or it isn't clear which
        preset = found[0]
        changes = self.core.changes_for(preset["steps"])
        memory = {}
        for control, value in changes:
            old = self.core.values.get(control["address"])
            if old is not None and abs(float(old) - float(value)) > SAME:
                memory[control["address"]] = (control, old, value)
        self.send_preset(changes)
        if remember_as:
            self.memory[remember_as] = memory
        if changes:
            self.core.note(f"{when} \u2192 preset {preset['name']}")

    def put_back(self, key, when):
        """Undo the start preset, except for anything you've changed since."""
        memory = self.memory.pop(key, {})
        changes = [(control, old) for address, (control, old, value) in memory.items()
                   if abs(float(self.core.values.get(address, old)) - float(value)) <= SAME]
        if changes:
            self.send_preset(sorted(changes, key=lambda change: bool(change[1])))
            self.core.note(f"{when} \u2192 put {len(changes)} back")

    # ---------- for the window ----------
    def set_group(self, key, on):
        if key in self.settings["groups"] and isinstance(on, bool):
            self.commit(groups={**self.settings["groups"], key: on})

    def set_chat(self, rows, sound):
        self.commit(chat=rows, sound=sound)

    def set_announce(self, on, nickname, hide):
        self.commit(announce={"on": on, "nickname": nickname, "hide": hide})
        if on is not True:
            self.next_line = None

    def set_auto(self, key, start, end, restore):
        if key in self.settings["auto"]:
            rule = {"start": str(start), "end": "" if restore is True else str(end),
                    "restore": restore is True}
            self.commit(auto={**self.settings["auto"], key: rule})
            self.memory.pop(key, None)

    def chat_problem(self, row, taken):
        """Why a saved message might not work by voice, or an empty string."""
        said = self.trigger(row)
        if not row["text"]:
            return ""
        if not said:
            return "Type what you'll say, in words"
        unknown = sorted({w for w in said.split() if not self.core.word_check(w)})
        if unknown:
            return f"The recognizer doesn't know: {', '.join(unknown)}"
        if f"say {said}" in taken:
            return "A toggle or preset already uses that phrase"
        if any(self.trigger(other) == said and other["text"] not in ("", row["text"])
               for other in self.settings["chat"]):
            return "Another message uses the same words, so voice skips both"
        return ""

    def page(self, taken):
        groups = [{"key": key, "title": title, "on": self.on(key),
                   "commands": [{"say": said[0], "taken": said[0] in taken}
                                for _, _, group, said in COMMANDS if group == key]}
                  for key, title, _ in GROUPS]
        return {"groups": groups, "sound": self.settings["sound"], "height": self.settings["height"],
                "announce": {**self.settings["announce"], "hidden_line": HIDDEN_LINE, "icon": ANNOUNCE_ICON},
                "chat": [{**row, "problem": self.chat_problem(row, taken)}
                         for row in self.settings["chat"]],
                "auto": [{"key": key, "starts": starts, "ends": ends, "state": state,
                          **self.settings["auto"][key]}
                         for key, state, starts, ends in TRIGGERS]}

    def live(self):
        return {"states": {k: v for k, v in self.states.items() if k in self.seen}, "height": self.height(),
                "scaling": self.core.values.get(ALLOWED) is not False}
