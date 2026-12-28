"""App state: the current avatar, saved setups and carrying out commands."""
import json
import os
import re
import shutil
import socket
import sys
import threading
import time
from collections import Counter, deque

import actions
import commands
import discover
import names
import vrchat

ROOT = os.path.dirname(os.path.abspath(__file__))
# An installed copy can't write beside itself, so it keeps your files in your own profile.
DATA = (os.path.join(os.environ["LOCALAPPDATA"], "V2OSC") if getattr(sys, "frozen", False)
        else os.path.join(ROOT, "data"))
AVATAR_ID = re.compile(r"avtr_[0-9a-fA-F-]+")


def _when_free(action):
    """Windows refuses to replace a file while something else has it open."""
    for attempt in range(50):
        try:
            return action()
        except PermissionError:
            if attempt == 49:
                raise
            time.sleep(0.02)


def _load(path, default):
    def read():
        with open(path, encoding="utf-8") as handle:
            return json.load(handle)

    try:
        value = _when_free(read)
        if not isinstance(value, type(default)):
            raise ValueError("unexpected contents")
        return value
    except FileNotFoundError:
        return default
    except ValueError:  # only bad contents: a busy file is not a damaged one
        # Keep a damaged file aside instead of silently writing over it.
        os.replace(path, path + ".damaged")
        return default


def clean_steps(steps):
    """[{param, value}] with anything malformed or repeated dropped.

    Whole-number settings are marked "int", because a full slider arrives from the
    window as a plain 1 and would otherwise look the same.
    """
    result, seen = [], set()
    for step in steps if isinstance(steps, list) else []:
        if not isinstance(step, dict) or not isinstance(step.get("param"), str):
            continue
        value = step.get("value")
        if not isinstance(value, (bool, int, float)):
            continue
        whole = bool(step.get("int")) and not isinstance(value, bool)
        if whole:
            value = int(round(min(255, max(0, value))))
        elif not isinstance(value, bool):
            value = min(1.0, max(0.0, float(value)))
        # One avatar's switch can be another's slider, so each kind is kept.
        key = (step["param"], isinstance(value, bool), whole)
        if key in seen:
            continue
        seen.add(key)
        result.append({"param": step["param"], "value": value})
        if whole:
            result[-1]["int"] = True
        if isinstance(step.get("name"), str):  # global presets remember it, to match by
            result[-1]["name"] = step["name"]
    return result


def _words(name, param):
    words = {names.spoken(name), names.spoken(names.clean(param))}
    return {w for w in words if discover.meaningful(w)}


def retagged(saved, current):
    """{old: new} for saved parameters whose VRCFury tag has changed.

    Only when there's no doubt: one saved name, and one place it can have gone.
    """
    gone, here = {}, {}
    for param in set(saved) - set(current):
        gone.setdefault(discover.untagged(param), []).append(param)
    for param in current:
        if param not in saved:
            here.setdefault(discover.untagged(param), []).append(param)
    moved = {}
    for base, old in gone.items():
        new = here.get(base, [])
        if new:  # VRCFury's spare copies wrap the original: VF9_VF2_Hat
            first = min(new, key=len)
            if all(param.endswith(first) for param in new):
                new = [first]
        if len(old) == 1 and len(new) == 1:
            moved[old[0]] = new[0]
    return moved


def _leaf(menu):
    return names.spoken(menu.split("\u203a")[-1])


def _parent(param):
    """The menu a parameter sits in, as spoken: "VF1_TOP Menu/Dress" -> "top"."""
    parts = names.untag(discover.untagged(param)).split("/")
    return re.sub(r" menu$", "", names.spoken(names.clean(parts[-2]))) if len(parts) > 1 else ""


def _same_name(control, entry, menus):
    """Whether a saved name points at this control. Never across left and right."""
    sides = [{"left", "right"} & set(names.spoken(names.clean(p, split=False)).split())
             for p in (control["param"], entry["param"])]
    if sides[0] and sides[1] and sides[0] != sides[1]:
        return False
    name, last = names.spoken(entry.get("name", "")), names.spoken(names.clean(entry["param"]))
    if last and name.endswith(" " + last):
        qualifier, parent = name[:-len(last) - 1], _parent(entry["param"])
        renamed = {_leaf(new) for old, new in menus.items() if _leaf(old) == parent}
        if parent and qualifier in {parent} | renamed:  # its menu is what told it apart
            return names.spoken(control.get("name", "")) == name or (
                names.spoken(names.clean(control["param"])) == last
                and _leaf(control.get("menu", "")) == qualifier)
    return bool(_words(entry.get("name", ""), entry["param"])
                & _words(control.get("name", ""), control["param"]))


def _same_parameter(entry, controls, fits):
    """Where this entry's parameter is now, whatever tag it has. More than one means unclear."""
    base = discover.untagged(entry["param"])
    same = [c for c in controls if fits(c, entry) and discover.untagged(c["param"]) == base]
    listed = [c for c in same if not c.get("spare")]
    if listed or not same:
        return listed
    first = min(same, key=lambda c: len(c["param"]))  # VRCFury's spares wrap the original
    return [first] if all(c["param"].endswith(first["param"]) for c in same) else same


def match(entries, controls, fits, by_name=True, menus=None):
    """Find things saved for every avatar on one avatar.

    The same parameter wins, then the same one under another tag. Otherwise a control
    with the same name, as long as only one fits. Returns ([(control, entry)], entries
    this avatar doesn't have). With by_name=False the second list is what may still be
    looked for by name.
    """
    by_param = {c["param"]: c for c in controls}
    found, rest, claimed = [], [], set()
    for entry in entries:
        control = by_param.get(entry["param"])
        if control and control["param"] not in claimed and fits(control, entry):
            found.append((control, entry))
            claimed.add(control["param"])
        else:
            rest.append(entry)
    # In a fixed order, so saving a list in another order can't change who gets what.
    unplaced, unclear = [], []
    for entry in sorted(rest, key=lambda e: e["param"]):
        same = _same_parameter(entry, controls, fits)
        if len(same) > 1:
            unclear.append(entry)  # guessing by name would be worse still
        elif same and same[0]["param"] not in claimed:
            found.append((same[0], entry))
            claimed.add(same[0]["param"])
        else:
            unplaced.append(entry)
    if not by_name:
        return found, [e for e in rest if any(e is u for u in unplaced)]
    missing = unclear
    for entry in unplaced:
        same = [c for c in controls if c["param"] not in claimed and fits(c, entry)
                and _same_name(c, entry, menus or {})]
        if len(same) == 1:
            found.append((same[0], entry))
            claimed.add(same[0]["param"])
        else:
            missing.append(entry)
    return found, missing


def step_fits(control, step):
    if control["type"] == "Float":
        return not isinstance(step["value"], bool) and not step.get("int")
    if control["type"] == "Int":
        return isinstance(step["value"], bool) or bool(step.get("int"))
    return isinstance(step["value"], bool)


def match_steps(steps, controls, menus=None):
    return match(steps, controls, step_fits, menus=menus)


def shared_fits(control, entry):
    # "spare" marks a parameter that isn't listed: only added controls can claim it.
    return ((control["type"] == "Float") == (entry.get("type") == "Float")
            and (entry["custom"] or not control.get("spare")))


def clean_extra(value, param):
    """A saved list of parameters: each once, without param itself."""
    if not isinstance(value, list):
        return []
    return list(dict.fromkeys(e for e in value if isinstance(e, str) and e != param))


def targets(control):
    """A control, followed by whatever else it changes. All of them take the same value."""
    return [control, *({**extra, "name": control["name"]} for extra in control.get("more", []))]


def clean_shared(entries):
    """Toggle settings used on every avatar, with anything malformed dropped."""
    result = []
    for entry in entries if isinstance(entries, list) else []:
        if not (isinstance(entry, dict) and isinstance(entry.get("param"), str)
                and isinstance(entry.get("name"), str)):
            continue
        also = entry.get("also")
        result.append({"param": entry["param"], "name": entry["name"], "type": str(entry.get("type")),
                       "also": [str(a) for a in (also if isinstance(also, list) else [])],
                       "use": bool(entry.get("use", True)), "removed": bool(entry.get("removed")),
                       "custom": bool(entry.get("custom")),
                       "extra": clean_extra(entry.get("extra"), entry["param"])})
        if entry.get("auto") is not None:  # versions up to 2.1 didn't record it
            result[-1]["auto"] = bool(entry["auto"])
    return result


def phrases_of(preset):
    return {names.spoken(w) for w in [preset["name"], *preset["also"]]}


def clean_presets(presets):
    result = []
    for preset in presets if isinstance(presets, list) else []:
        if not isinstance(preset, dict) or not isinstance(preset.get("name"), str):
            continue
        also = preset.get("also")
        name = preset["name"].strip()
        steps = clean_steps(preset.get("steps"))
        if name and steps:
            result.append({"name": name, "steps": steps, "also": [
                str(a).strip() for a in (also if isinstance(also, list) else []) if str(a).strip()]})
    return result


def active(controls):
    return [c for c in controls if not c.get("removed")]


def keep_places(order, old, available):
    """Leave room for anything missing from the avatar right now, after what it followed."""
    for i, param in enumerate(old):
        if param not in order and param not in available:
            previous = next((p for p in reversed(old[:i]) if p in order), None)
            order.insert(order.index(previous) + 1 if previous else 0, param)
    return order


def interleave(slots, own, shared):
    """An avatar's own presets and the global ones, mixed the way you dragged them.

    slots only says which of the two comes next, so the order of the global ones
    stays the same on every avatar.
    """
    waiting = {False: list(own), True: list(shared)}
    mixed = [waiting[bool(s)].pop(0) for s in slots if waiting[bool(s)]] if isinstance(slots, list) else []
    return mixed + waiting[False] + waiting[True]


def _save(path, value):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path + ".tmp", "w", encoding="utf-8") as handle:
        json.dump(value, handle, indent=1)
    _when_free(lambda: os.replace(path + ".tmp", path))


class Core:
    def __init__(self, data_dir=DATA, sender=None):
        self.data = data_dir
        self.sender = sender or vrchat.Sender()
        self.lock = threading.RLock()
        self.settings = {"wake": "computer", "mode": "each", "mic": "", "listening": True,
                         "theme": "midnight", "sort": "", "size": "", "widths": {}, "skip_welcome": False,
                         "wait": 10,  # seconds it stays awake, in "stay" mode
                         "forever": False,       # no time limit on that
                         "stay_commands": True,  # "stay awake" and "stay awake off" by voice
                         "whisper": False,       # a second try with Whisper when Vosk isn't sure
                         "sound_heard": False, "sound_asleep": False, "sound_done": False, "sound_failed": False,
                         "sound_error": False, "volume": 50, "speaker": "",
                         # Nothing outside V2OSC's own folder is changed or read until allowed.
                         "fix_files": False, "use_vrcx": False, "vrcx_path": ""}
        # A value of the wrong kind is ignored, so only a real "true" grants a permission.
        saved = _load(os.path.join(self.data, "settings.json"), {})
        self.settings.update({k: v for k, v in saved.items()
                              if k not in self.settings or type(v) is type(self.settings[k])})
        # Renames that follow a toggle to other avatars, and menus you've renamed.
        self.labels = self.load_renames()
        self.menus = self.words_file("menus.json")
        stored = _load(os.path.join(self.data, "voice_names.json"), {})
        self.voice_names = {k: [w for w in v if isinstance(w, str)]
                            for k, v in stored.items() if isinstance(v, list)}
        self.previous = self.settings.get("previous")
        self.served = {}            # avatar_id -> {param: name} last shown on the Edit page
        self.served_shared = {}     # avatar_id -> {param: shared entry it was shown as part of}
        self.pending = None         # an avatar switch VRChat hasn't confirmed yet
        self.notice = ""
        self.reload_notice = ""
        self.awaiting = {}          # address -> (name, deadline) for unanswered changes
        self.history = []           # what "undo" would put back, newest last
        self.watching = None        # (changes, until): knock-on effects of a command
        self.asked = None           # avatar we asked for, so that switch can be undone
        self.word_check = lambda word: True  # replaced once the speech model loads
        self.files = vrchat.avatar_files()
        self.refresh_thumbs()
        self.avatar = None          # {"id","name","params"}
        self.controls = []
        self.presets = []
        self.values = {}            # address -> value
        self.restless = {}          # address -> when VRChat last changed it, a few times back
        self.counted = {}           # address -> the value that change is measured from
        self.sent_at = {}           # address -> when we last sent it
        self.picking = None         # watching for the toggle you flip in game
        self.clock = time.monotonic
        self.log = []
        self.heard = ""
        self.status = {"game": False, "port": "", "mic": "Starting", "warn": [], "sound": "", "whisper": ""}
        self.sound = lambda name: None  # app.py hands over the player
        self.version = 0            # bumps when the voice vocabulary must be rebuilt
        self.awake_until = 0.0
        self.window_open = False    # "stay" mode is taking commands without the wake word
        self.stamps = {}            # address -> when we last heard or set it
        self.tested = {}            # address tested -> [(control, value to put back)]
        self.generation = 0         # bumps on every avatar change
        self.changed_at = float("-inf")  # when VRChat last announced a change
        self.loaded_at = float("-inf")   # when the worn avatar was last (re)loaded
        self.game_seen, self.misses = False, 0
        self.game = actions.Game(self, _load, _save)
        last = self.settings.get("last")
        if last in self.files:
            self.switch(last)

    def words_file(self, name):
        """A {what: your word for it} file, ignoring anything that isn't words."""
        saved = _load(os.path.join(self.data, name), {})
        return {k: v for k, v in saved.items() if isinstance(v, str) and v}

    def load_renames(self):
        """Renames by the toggle's whole name. Versions up to 2.1 kept only the last word."""
        path = os.path.join(self.data, "renames.json")
        if os.path.exists(path):
            return self.words_file("renames.json")
        old = self.words_file("labels.json")
        folder = os.path.join(self.data, "avatars")
        places = {}  # old last word -> the toggles really saved under that rename
        files = vrchat.avatar_files() if old else {}
        for file in os.listdir(folder) if old and os.path.isdir(folder) else []:
            if not file.endswith(".json"):
                continue
            controls = _load(os.path.join(folder, file), {}).get("controls")
            try:  # 2.1 went by the toggle's label, which isn't always its parameter's end
                params = vrchat.read_avatar(files[file[:-5]])["params"]
                labels = {c["param"]: c["label"] for c in discover.toggles(params)}
            except (KeyError, OSError, ValueError):
                labels = {}
            for item in controls if isinstance(controls, list) else []:
                if isinstance(item, dict) and isinstance(item.get("param"), str):
                    word = labels.get(item["param"], item["param"].split("/")[-1])
                    if word in old and item.get("name") == old[word]:
                        places.setdefault(word, set()).add(discover.untagged(item["param"]))
        # Several places means it had already spilled, and there's no telling which was meant.
        renames = {bases.pop(): old[word] for word, bases in places.items() if len(bases) == 1}
        if old:
            _save(path, renames)
        return renames

    # ---------- what you've allowed ----------
    def vrcx(self):
        """The VRCX database to read, or None if you haven't allowed it."""
        if not self.settings["use_vrcx"]:
            return None
        return self.settings["vrcx_path"] or vrchat.find_vrcx()

    def refresh_thumbs(self):
        urls = vrchat.thumbnail_urls(self.vrcx())
        with self.lock:  # you may have said no while it was being read
            self.thumbs = urls if self.settings["use_vrcx"] else {}

    def blocked(self):
        """A warning when toggles can't work without the colour-menu fix."""
        if self.settings["fix_files"] or not any("#" in c["address"] for c in self.controls):
            return ""
        return "Some toggles here won't respond until you allow the colour-menu fix on Permissions."

    # ---------- avatars and setups ----------
    def setup_path(self, avatar_id):
        return os.path.join(self.data, "avatars", avatar_id + ".json")

    def load_avatar(self, avatar_id):
        if not isinstance(avatar_id, str) or not AVATAR_ID.fullmatch(avatar_id):
            return None
        if avatar_id not in self.files:
            self.files = vrchat.avatar_files()
        if avatar_id not in self.files:
            return None
        if self.settings["fix_files"]:
            vrchat.unblock(self.files[avatar_id], self.backup_dir())
        try:
            avatar = vrchat.read_avatar(self.files[avatar_id])
        except (OSError, ValueError):
            return None
        avatar["id"] = avatar_id  # never trust the ID written inside the file
        self.retag(avatar)
        return avatar

    def toggles(self, avatar):
        return discover.toggles(avatar["params"], self.menus)

    def retag(self, avatar):
        """A re-upload can change VRCFury's tags. Move what you saved to the new names."""
        path = self.setup_path(avatar["id"])
        with self.lock:
            if not os.path.exists(path):
                return
            setup = _load(path, {})
            listed = lambda value: [v for v in value if isinstance(v, dict)] if isinstance(value, list) else []
            rows = listed(setup.get("controls"))
            for preset in listed(setup.get("presets")):
                rows += listed(preset.get("steps"))
            rows = [r for r in rows if isinstance(r.get("param"), str)]
            extras = {e for r in rows for e in clean_extra(r.get("extra"), r["param"])}
            order = clean_extra(setup.get("order"), None)
            available = [p["param"] for p in avatar["params"]]
            moved = retagged({r["param"] for r in rows} | extras, available)
            # The order follows along, but never changes what counts as renamed.
            follow = {**retagged(set(order), available), **moved}
            placed = [follow.get(p, p) for p in order]
            if not moved and placed == order:
                return
            shutil.copyfile(path, path + ".before-retag")
            for row in rows:
                if row.get("home"):
                    row.setdefault("source", row["param"])
                row["param"] = moved.get(row["param"], row["param"])
                if isinstance(row.get("extra"), list):
                    row["extra"] = [moved.get(e, e) for e in clean_extra(row["extra"], None)]
            if order:
                setup["order"] = placed
            _save(path, setup)
            if moved:
                self.note(f'{avatar["name"]}: kept your settings for {len(moved)} renamed parameters')

    def backup_dir(self):
        return os.path.join(self.data, "osc_backup")

    def repair_all(self):
        """Fix every avatar file up front, so VRChat loads the good version."""
        fixed = 0
        for path in vrchat.all_avatar_files():
            if not self.settings["fix_files"]:  # checked each time: it can be taken back
                break
            fixed += vrchat.unblock(path, self.backup_dir())
        if fixed:
            self.note(f"Fixed OSC addresses in {fixed} avatar files with colour-coded menus")

    def check_reload(self, values):
        """A fixed file only takes effect once VRChat loads the avatar again."""
        path = self.files.get(self.avatar["id"]) if self.avatar else None
        stale = (path and values
                 and os.path.exists(vrchat.backup_path(path, self.backup_dir()))
                 and any(c["address"] not in values for c in self.controls))
        self.reload_notice = self.blocked() or (
            "Switch to another avatar and back once, so VRChat picks up the colour-menu fix."
            if stale else "")

    def saved_controls(self, avatar_id):
        saved = _load(self.setup_path(avatar_id), {}).get("controls", [])
        if not isinstance(saved, list):
            return []
        return [c for c in saved if isinstance(c, dict) and isinstance(c.get("param"), str)
                and isinstance(c.get("name"), str)]

    def build_controls(self, avatar, shared=True):
        """Saved edits plus every toggle not saved yet. Includes removed ones.

        shared=False gives this avatar's own settings, without the all-avatar ones.
        """
        by_param = {p["param"]: p for p in avatar["params"]}
        found = {c["param"]: c for c in self.toggles(avatar)}
        carried = self.carried(found)
        controls, seen = [], set()
        for item in self.saved_controls(avatar["id"]):
            param = item["param"]
            live = by_param.get(param)
            if live and param not in seen:
                item = {k: v for k, v in item.items() if k != "source"}  # apply_shared says
                custom = bool(item.get("custom", param not in found))
                base = found.get(param, {"menu": "Added", "main": False})
                menu = item.get("menu", base["menu"])
                if param in found and not custom:
                    menu = base["menu"]  # follows your menu renames
                    # "auto" means you never typed it, so it follows the naming rules.
                    # Older saves don't say: they're automatic if they match an old name.
                    old = [base["was"]] + ([] if item.get("chosen") else [base.get("old_name")])
                    if item.get("auto") or ("auto" not in item and item["name"] in old):
                        item = {**item, "name": carried.get(param, base["name"])}
                controls.append({"also": [], "use": True, **base, **item, **live, "menu": menu,
                                 "custom": custom, "removed": bool(item.get("removed"))})
                seen.add(param)
        for param, control in found.items():
            if param not in seen:
                name = carried.get(param, control["name"])
                controls.append({**control, "name": name, "also": [], "use": True,
                                 "custom": False, "removed": False})
        if shared:
            self.apply_shared(avatar, controls)
        # Your dragged order, last so it can't affect what matched. New things go after.
        order = clean_extra(_load(self.setup_path(avatar["id"]), {}).get("order"), None)
        place = {param: n for n, param in enumerate(order)}
        controls.sort(key=lambda c: place.get(c["param"], len(place)))
        for control in controls:
            if "disab" in control["name"].lower():  # named that way: don't turn it round
                control["inverted"] = False
        self.find_extras(avatar, controls, found)
        return controls

    @staticmethod
    def find_extras(avatar, controls, found, named=()):
        """Put where each control's extras are on this avatar in "more".

        "extra" stays as saved, so one that's missing here isn't lost for other avatars.
        """
        by_param = {p["param"]: p for p in avatar["params"]}
        bases = {}
        for p in avatar["params"]:
            bases.setdefault(discover.untagged(p["param"]), []).append(p)
        own = {c["param"]: c for c in [*named, *controls]}  # named as now, not only as first found
        for control in controls:
            # A shared toggle's list belongs to the parameter it was shared under.
            control["extra"] = clean_extra(control.get("extra"), control.get("source") or control["param"])
            more = {}
            for wanted in control["extra"]:
                same = [by_param[wanted]] if wanted in by_param else bases.get(discover.untagged(wanted), [])
                if len(same) > 1:  # VRCFury's spare copies wrap the original
                    first = min(same, key=lambda p: len(p["param"]))
                    same = [first] if all(p["param"].endswith(first["param"]) for p in same) else []
                if same and same[0]["type"] == control["type"] and same[0]["param"] != control["param"]:
                    known = own.get(same[0]["param"]) or found.get(same[0]["param"], {})
                    inverted = bool(known.get("inverted")) and "disab" not in known.get("name", "").lower()
                    # "saved" is the name it's listed under, which may carry another avatar's tag.
                    more[same[0]["param"]] = {**same[0], "inverted": inverted, "saved": wanted}
            control["more"] = list(more.values())

    def carried(self, found):
        """{param: your name for it}, from renaming the same toggle on another avatar."""
        bases = Counter(discover.untagged(param) for param in found)
        return {param: self.labels[base] for param in found
                for base in [discover.untagged(param)]
                if bases[base] == 1 and self.labels.get(base)}

    def rename_menu(self, originals, new):
        """Rename menus, given their original names, on every avatar. "" puts them back.

        Returns {"name": what it's called now, "warning": ""}.
        """
        new = " ".join(str(new).split())[:40]
        originals = [o for o in originals if isinstance(o, str) and o not in ("", "Other")] \
            if isinstance(originals, list) else []
        if not originals or new == "Other":
            return {"name": "", "warning": "That one can't be renamed."}
        with self.lock:
            for original in originals:
                # Typing one of their own names means "put these back", not "merge them".
                if new and new not in originals:
                    self.menus[original] = new
                else:
                    self.menus.pop(original, None)
            _save(os.path.join(self.data, "menus.json"), self.menus)
            if self.avatar and self.avatar["loaded"]:
                self.controls = active(self.build_controls(self.avatar))
                self.presets = self.load_presets(self.avatar["id"], self.controls)
                self.invalidate()
        unknown = sorted({w for w in names.spoken(new).split() if not self.word_check(w)})
        warning = f"The recognizer doesn't know: {', '.join(unknown)}" if unknown else ""
        return {"name": new or originals[0], "warning": warning}

    def opened(self, avatar_id, controls):
        """Note what the window was shown, to tell your changes from ours when it saves."""
        self.served[avatar_id] = {c["param"]: c["name"] for c in controls}
        self.served_shared[avatar_id] = {c["param"]: c["source"] for c in controls if c.get("source")}

    def global_controls_path(self):
        return os.path.join(self.data, "global_controls.json")

    def global_controls(self):
        return clean_shared(_load(self.global_controls_path(), []))

    def apply_shared(self, avatar, controls):
        """Lay the all-avatar settings over this avatar's controls."""
        listed = {c["param"] for c in controls}
        spare = [{**p, "name": names.clean(p["param"]), "spare": True}
                 for p in avatar["params"] if p["param"] not in listed]
        # The same parameter first, wherever it is. Only then go by name.
        found, missing = match(self.global_controls(), controls + spare, shared_fits, by_name=False)
        for pool in (controls, spare):
            claimed = {c["param"] for c, _ in found}
            more, missing = match(missing, [c for c in pool if c["param"] not in claimed], shared_fits,
                                  menus=self.menus)
            found += more
        for control, entry in found:
            settings = {"also": list(entry["also"]), "use": entry["use"], "removed": entry["removed"],
                        "extra": list(entry["extra"]), "shared": True, "source": entry["param"]}
            if control.pop("spare", False):  # one you added: it appears wherever it exists
                controls.append({**control, **settings, "name": entry["name"],
                                 "menu": "Added", "main": False, "custom": True})
            else:  # an automatic name stays each avatar's own
                old_auto = "auto" not in entry and entry["name"] == control.get("was")
                name = "" if entry.get("auto") or old_auto else entry["name"]
                control.update(settings, name=name or control["name"])

    @staticmethod
    def flipped(control, value):
        """Some parameters mean the opposite of their short name ("...Disabled")."""
        return (not value) if control.get("inverted") else value

    def shown(self, control):
        """A control's state the way the app words it, or None if unknown."""
        value = self.values.get(control["address"])
        return None if value is None else self.flipped(control, value)

    def default_controls(self, avatar_id):
        """The toggles as first found: no renames, extra words or removals."""
        avatar = self.load_avatar(avatar_id)
        if avatar is None:
            return None
        return [{**control, "also": [], "use": True, "custom": False, "removed": False}
                for control in self.toggles(avatar)]

    def own_presets(self, avatar_id):
        return clean_presets(_load(self.setup_path(avatar_id), {}).get("presets"))

    def global_path(self):
        return os.path.join(self.data, "global_presets.json")

    def global_presets(self):
        return clean_presets(_load(self.global_path(), []))

    def editor_presets(self, avatar_id, controls):
        """This avatar's presets plus every global one, worded for this avatar."""
        shared = []
        for preset in self.global_presets():
            found, missing = match_steps(preset["steps"], controls, self.menus)
            steps = [{"param": c["param"], "value": s["value"],
                      **({"int": True} if s.get("int") else {})} for c, s in found]
            # "shown" remembers which saved step each of these came from, so saving
            # doesn't depend on what this avatar's list looks like by then.
            shared.append({**preset, "global": True, "steps": steps, "elsewhere": missing,
                           "shown": {c["param"]: s for c, s in found}})
        slots = _load(self.setup_path(avatar_id), {}).get("slots")
        return interleave(slots, self.own_presets(avatar_id), shared)

    def load_presets(self, avatar_id, controls):
        """What can be said and clicked on this avatar."""
        presets = self.editor_presets(avatar_id, controls)
        own = set().union(*(phrases_of(p) for p in presets if not p.get("global")))
        # A global preset needs something to change here, and the avatar's own one wins.
        return [p for p in presets
                if not p.get("global") or (p["steps"] and not phrases_of(p) & own)]

    def merge_global(self, preset, controls):
        """An edited global preset, without losing what other avatars need."""
        shown = preset.get("shown")
        shown = shown if isinstance(shown, dict) else {}
        by_param = {c["param"]: c for c in controls}
        steps = []
        edited = clean_steps(preset.get("steps"))
        chosen = {step["param"] for step in edited}
        for step in edited:
            old = next(iter(clean_steps([shown.get(step["param"])])), None)
            # If you've since set that parameter itself, this one stays separate.
            if old and (old["param"] == step["param"] or old["param"] not in chosen):  # keep the parameter and name it was saved under
                steps.append({**step, "param": old["param"], "name": old.get("name", "")})
            else:
                name = by_param.get(step["param"], {}).get("name")
                steps.append({**step, "name": name or names.clean(step["param"])})
        # Then everything this avatar never showed. A step chosen here wins.
        return {**preset, "steps": clean_steps(steps + clean_steps(preset.get("elsewhere")))}

    def switch(self, avatar_id, fresh=False, generation=None):
        """Show an avatar. fresh=True means the game just (re)loaded it.

        generation, if given, drops the change when a newer one arrived meanwhile.
        Returns the generation now showing, or None if nothing was changed.
        """
        avatar = self.load_avatar(avatar_id)
        with self.lock:
            if generation is not None and generation != self.generation:
                return  # loading the file was slow and you've changed avatar since
            # Inside the lock, so a Save can't happen between reading and showing.
            controls = active(self.build_controls(avatar)) if avatar else []
            presets = self.load_presets(avatar_id, controls) if avatar else []
            same = bool(self.avatar) and self.avatar["id"] == avatar_id
            if same and not fresh and avatar is None:
                return  # still waiting for its file; nothing changed
            if not same and self.avatar:
                self.previous = self.settings["previous"] = self.avatar["id"]
            if not same:  # toggle history belongs to the avatar you took off
                asked = self.avatar and self.asked == avatar_id
                self.history = [("wear", self.avatar["id"])] if asked else []
                self.watching = self.asked = None
            elif fresh:  # a reload resets the toggles, so there's nothing to put back
                self.history = [step for step in self.history if step[0] == "wear"]
                self.watching = None
            if fresh or not same:
                self.values, self.stamps, self.tested = {}, {}, {}
                self.restless, self.counted, self.sent_at, self.picking = {}, {}, {}, None
                self.heard = ""
                self.awaiting, self.reload_notice = {}, ""
                self.generation += 1
                self.loaded_at = time.monotonic()
                self.game.new_avatar()
            self.avatar = {**(avatar or {"id": avatar_id, "name": "Unknown avatar",
                                         "params": []}), "loaded": avatar is not None}
            self.controls, self.presets = controls, presets
            self.reload_notice = self.blocked()
            self.invalidate()
            if avatar:
                self.settings["last"] = avatar_id
                self.save_settings()
            return self.generation

    def invalidate(self):
        """Throw away anything half-heard: what can be said has changed."""
        with self.lock:
            self.version += 1
            self.awake_until = 0.0

    def save_setup(self, avatar_id, edited, presets=None, acts=None):
        """Save the Edit and Presets pages. presets=None keeps the saved ones.

        acts is what you did that the lists alone don't show: "dragged" and
        "presets_dragged", and "deleted", the all-avatar controls you removed.
        """
        acts = acts if isinstance(acts, dict) else {}
        avatar = self.load_avatar(avatar_id)
        if avatar is None or not isinstance(edited, list):
            return False
        with self.lock:
            available = {p["param"] for p in avatar["params"]}
            found = {c["param"]: c for c in self.toggles(avatar)}
            bases = Counter(discover.untagged(param) for param in found)
            before = {c["param"]: c for c in self.build_controls(avatar)}
            seen_it = lambda param: served is None or param in served  # did the page show it?
            # This avatar's file only ever holds its own settings, so that stopping
            # sharing somewhere else gives them back.
            local = {c["param"]: c for c in self.build_controls(avatar, shared=False)}
            stored = {c["param"]: c for c in self.saved_controls(avatar_id)}
            # The window may still hold the names from before the avatar was re-uploaded.
            edited, presets = [dict(c) for c in edited if isinstance(c, dict)], presets
            # "elsewhere" belongs to other avatars, so it is never moved to this one's names.
            steps = [s for p in presets or [] if isinstance(p, dict) and isinstance(p.get("steps"), list)
                     for s in p["steps"] if isinstance(s, dict)]
            sent_as = [r["param"] for r in edited + steps if isinstance(r.get("param"), str)]
            sent_as += [e for row in edited for e in clean_extra(row.get("extra"), None)]
            moved = retagged(sent_as, list(available))
            for row in edited + steps:
                if row.get("param") in moved:
                    row["param"] = moved[row["param"]]
            for row in edited:
                # A saved name stays, even if this avatar tags it differently: for a
                # shared toggle it's another avatar's name for it.
                saved = before.get(row.get("param"), {}).get("extra", [])
                row["extra"] = [e if e in saved else moved.get(e, e)
                                for e in clean_extra(row.get("extra"), None)]
            for preset in presets or []:
                if isinstance(preset, dict) and isinstance(preset.get("shown"), dict):
                    # Only the key: the step itself stays as saved, for the other avatars.
                    preset["shown"] = {moved.get(k, k): v for k, v in preset["shown"].items()}
            lost = {discover.untagged(r["param"]) for r in edited
                    if isinstance(r.get("param"), str) and r["param"] not in available}
            served = self.served.get(avatar_id)
            shown_as = None
            if served is not None:
                shown_as = {moved.get(k, k): v for k, v in self.served_shared.get(avatar_id, {}).items()}
                served = {moved.get(k, k): v for k, v in served.items()}
                for row in edited:  # a name you didn't touch is whatever it is called now
                    param = row.get("param")
                    if isinstance(param, str) and param in before and param in served \
                            and row.get("name") == served[param]:
                        row["name"] = before[param]["name"]
            keys = ("param", "name", "also", "menu", "use", "custom", "removed", "extra")
            automatic = lambda param, name, custom: bool(
                not custom and param in found and name == found[param]["name"])
            own_copy = lambda control: {**{k: control[k] for k in keys}, "chosen": True,
                                        "auto": automatic(control["param"], control["name"], control["custom"])}
            controls, seen, everywhere = [], set(), []
            types = {p["param"]: p["type"] for p in avatar["params"]}
            entries = {e["param"]: e for e in self.global_controls()}
            added = {param: e["custom"] for param, e in entries.items()}
            # Only what the window knew was shared may be changed for all avatars.
            known = set()
            for item in edited:
                param = item.get("param")
                if param not in available or param in seen:
                    continue
                custom = bool(item.get("custom")) or param not in found
                removed = bool(item.get("removed"))
                if isinstance(item.get("source"), str):
                    known.add(item["source"])
                if custom and removed and not item.get("shared"):
                    continue  # your own controls are simply deleted
                seen.add(param)
                name = str(item.get("name", "")).strip()
                also = [str(a).strip() for a in item.get("also", []) if str(a).strip()]
                kept = {"param": param, "name": name, "also": also,
                        "menu": str(item.get("menu") or "Other"),
                        "use": bool(item.get("use", True)) and bool(name),
                        "custom": custom, "removed": removed, "chosen": True,
                        "auto": automatic(param, name, custom),
                        "extra": clean_extra(item.get("extra"), item.get("shared") and item.get("source") or param)}
                if item.get("shared"):
                    source = item.get("source")
                    source = source if isinstance(source, str) else param
                    was_shared = before.get(param, {}).get("shared")
                    entry = entries.get(source)
                    wording = {}
                    if was_shared and entry and name == before[param]["name"]:
                        wording = {"name": entry["name"], "auto": entry.get("auto")}
                    # An existing entry stays "added" or not, wherever you edit it from.
                    everywhere.append({**kept, **wording, "type": types[param], "param": source,
                                       "custom": added.get(source, custom) if was_shared else custom})
                    if was_shared:
                        if param in stored:
                            controls.append(stored[param])
                        elif not custom and param in local:
                            controls.append(own_copy(local[param]))
                    else:  # newly shared: what you chose is this avatar's too
                        # "home" marks a control of yours that deleting everywhere removes.
                        controls.append({**kept, "home": True, "source": source} if custom else kept)
                    continue
                controls.append(kept)
                # A rename carries over to the same toggle on other avatars.
                old, base = before.get(param), discover.untagged(param)
                if old and not custom and name and name != old["name"] and bases[base] == 1:
                    if name == found[param]["name"]:
                        self.labels.pop(base, None)
                    else:
                        self.labels[base] = name
            # Menu controls are never forgotten, or they'd come back as new.
            for param, old in before.items():
                if param not in seen and not old["custom"]:
                    seen.add(param)
                    controls.append(own_copy(local.get(param, old)))
            # Keep edits for parameters that are missing from the file right now.
            controls += [c for c in self.saved_controls(avatar_id)
                         if c["param"] not in seen
                         and (c["param"] not in available or not seen_it(c["param"]))]
            edited_shared = None
            setup = _load(self.setup_path(avatar_id), {})
            slots = setup.get("slots")
            if presets is None:
                own = self.own_presets(avatar_id)
            else:
                presets = [p for p in presets if isinstance(p, dict)]
                own = clean_presets([p for p in presets if not p.get("global")])
                edited_shared = [p for p in presets if p.get("global")]
                # Which of them are global, top to bottom (only those that will be kept).
                # Only once you've dragged one; otherwise your own stay above the global.
                if acts.get("presets_dragged") or slots:
                    slots = [bool(p.get("global")) for p in presets
                             if str(p.get("name", "")).strip()
                             and (clean_steps(p.get("steps"))
                                  or p.get("global") and clean_steps(p.get("elsewhere")))]
            record = {"avatar": avatar["name"], "controls": controls, "presets": own}
            # Toggle order is only kept once you've changed it, so new toggles
            # otherwise stay wherever they naturally belong.
            order = [c["param"] for c in edited if isinstance(c.get("param"), str)]
            if acts.get("dragged") or setup.get("order"):
                record["order"] = keep_places(order, clean_extra(setup.get("order"), None), available)
            if isinstance(slots, list) and slots != sorted(slots, key=bool):
                record["slots"] = slots
            _save(self.setup_path(avatar_id), record)
            sent = {item.get("param") for item in edited}
            deleted = {c["source"] for p, c in before.items()
                       if c.get("shared") and c["custom"] and p not in sent
                       and discover.untagged(p) not in lost and seen_it(p)
                       # One that only became shared while the page was open stays.
                       and (shown_as is None or shown_as.get(p) == c["source"])}
            # What you removed with the button goes, even if something took its place.
            shared_here = {c["source"]: c for c in before.values() if c.get("shared") and c["custom"]}
            pressed = acts.get("deleted")
            removed = {d for d in pressed if isinstance(d, str) and d in shared_here} \
                if isinstance(pressed, list) else set()
            deleted |= removed
            self.save_shared(everywhere, known | deleted)
            for_good = {d: (names.spoken(shared_here[d]["name"]), shared_here[d]["type"]) for d in removed}
            self.forget_home_copies(avatar_id, deleted, for_good)
            _save(os.path.join(self.data, "renames.json"), self.labels)
            if edited_shared is not None:  # last, so new controls and names are known
                after = self.build_controls(avatar)
                _save(self.global_path(),
                      clean_presets([self.merge_global(p, after) for p in edited_shared]))
            # Global things may have changed, so refresh the worn avatar either way.
            if self.avatar and self.avatar["loaded"]:
                self.controls = active(self.build_controls(self.avatar))
                self.presets = self.load_presets(self.avatar["id"], self.controls)
                self.invalidate()
        return True

    def save_shared(self, edited, replaced):
        """Update the all-avatar list without reordering it: the order settles ties."""
        key = lambda entry: (entry["param"], entry["type"] == "Float")
        fresh = {key(e): e for e in edited}
        entries = []
        for entry in self.global_controls():
            if key(entry) in fresh:
                entries.append(fresh.pop(key(entry)))
            elif entry["param"] not in replaced:
                entries.append(entry)
        _save(self.global_controls_path(), clean_shared(entries + list(fresh.values())))

    def forget_home_copies(self, current, deleted, for_good=None):
        """Deleting an added control everywhere also removes it where it was made.

        for_good is {param: (name, type)} of those removed with the button. A control you
        added separately elsewhere goes too, only if parameter, name and type all match.
        """
        folder = os.path.join(self.data, "avatars")
        bases = {discover.untagged(param) for param in deleted}
        left = {discover.untagged(e["param"]) for e in self.global_controls()}

        def kind(avatar_id, param):
            try:
                params = vrchat.read_avatar(self.files[avatar_id])["params"]
            except (KeyError, OSError, ValueError):
                return None  # can't tell, so it stays
            return next((p["type"] for p in params if p["param"] == param), None)

        def gone(control, avatar_id):
            if not control.get("home"):
                wanted = (for_good or {}).get(control.get("param"))
                return (bool(wanted) and bool(control.get("custom"))
                        and names.spoken(str(control.get("name", ""))) == wanted[0]
                        and kind(avatar_id, control["param"]) == wanted[1])
            if isinstance(control.get("source"), str):
                return control["source"] in deleted
            param = control.get("param")  # saved by 2.1: go by the parameter, if that's clear
            return isinstance(param, str) and (param in deleted or (
                discover.untagged(param) in bases and discover.untagged(param) not in left))
        for file in os.listdir(folder) if deleted else []:
            avatar_id = file[:-5]
            if not file.endswith(".json") or avatar_id == current:
                continue
            setup = _load(self.setup_path(avatar_id), {})
            controls = setup.get("controls")
            if not isinstance(controls, list):
                continue
            kept = [c for c in controls if not (isinstance(c, dict) and gone(c, avatar_id))]
            if len(kept) != len(controls):
                _save(self.setup_path(avatar_id), {**setup, "controls": kept})

    def preset_problems(self, avatar_id):
        """Why a saved preset might not work by voice, or an empty string."""
        avatar = self.load_avatar(avatar_id)
        if avatar is None:
            return ""
        controls = active(self.build_controls(avatar))
        presets = self.load_presets(avatar_id, controls)
        said = [names.spoken(w) for p in presets for w in [p["name"], *p["also"]]]
        unknown = sorted({w for phrase in said for w in phrase.split() if not self.word_check(w)})
        if unknown:
            return f"The recognizer doesn't know: {', '.join(unknown)}"
        clashes = commands.table(controls, presets)[1]
        # Both the whole phrase ("goggles off") and the bare name ("goggles").
        taken = set(said) & (clashes | set(commands.clashing_names(clashes)))
        taken |= set(said) & set(commands.wear_table(self.voice_names, self.previous)[0])
        taken |= set(said) & {commands.UNDO}
        if taken:
            return f"Already used for something else, so voice skips it: {', '.join(sorted(taken))}"
        return ""

    def save_settings(self):
        _save(os.path.join(self.data, "settings.json"), self.settings)

    # ---------- changing avatar ----------
    def avatar_name(self, avatar_id):
        avatar = self.load_avatar(avatar_id)
        return avatar["name"] if avatar else "that avatar"

    def wear(self, avatar_id, undoable=True):
        """Ask VRChat to switch. Returns (sent, message for the Activity page)."""
        if not isinstance(avatar_id, str) or not AVATAR_ID.fullmatch(avatar_id):
            return False, ""
        name = self.avatar_name(avatar_id)
        with self.lock:
            if self.avatar and self.avatar["id"] == avatar_id:
                return False, self.note(f"Already wearing {name}")
            self.sender.send("/avatar/change", avatar_id, "String")
            self.asked = avatar_id if undoable else None
            self.pending = {"id": avatar_id, "name": name, "until": time.monotonic() + 30}
            self.notice = ""
            return True, self.note(f"Asked VRChat to switch to {name}")

    def check_pending(self):
        """VRChat says nothing when it refuses, so give up after a few seconds."""
        with self.lock:
            for address, (name, deadline) in list(self.awaiting.items()):
                if time.monotonic() > deadline:
                    del self.awaiting[address]
                    if not self.status["port"]:  # we can only hear echoes if the port is ours
                        self.notice = f"VRChat didn't respond to {name}, so it may not have changed."
                        self.note(self.notice)
                        self.chime("failed")
            if not self.pending:
                return
            if self.avatar and self.avatar["id"] == self.pending["id"]:
                self.pending = None
            elif time.monotonic() > self.pending["until"]:
                self.notice = (f'VRChat didn\'t switch to {self.pending["name"]}. '
                               "Add it to your favorites in game, then try again.")
                self.note(self.notice)
                self.chime("failed")
                self.pending = self.asked = None

    def set_voice_name(self, avatar_id, text):
        """Returns any problem with the chosen words, or an empty string."""
        if not isinstance(avatar_id, str) or not AVATAR_ID.fullmatch(avatar_id):
            return "Unknown avatar"
        words = [w.strip() for w in str(text).split(",") if names.spoken(w)]
        with self.lock:
            if words:
                self.voice_names[avatar_id] = words
            else:
                self.voice_names.pop(avatar_id, None)
            _save(os.path.join(self.data, "voice_names.json"), self.voice_names)
            self.invalidate()
            spoken = [names.spoken(w) for w in words]
            unknown = sorted({w for phrase in spoken for w in phrase.split()
                              if not self.word_check(w)})
            if unknown:
                return f"The recognizer doesn't know: {', '.join(unknown)}"
            for other, theirs in self.voice_names.items():
                if other != avatar_id and {names.spoken(w) for w in theirs} & set(spoken):
                    return "Another avatar has this name, so voice skips both"
        return ""

    # ---------- presets ----------
    def changes_for(self, steps, controls=None):
        """[(control, value to send)] for a preset's steps on the worn avatar."""
        by_param = {c["param"]: c for c in controls or self.controls}
        chosen = [(by_param[s["param"]], s["value"]) for s in clean_steps(steps)
                  if s["param"] in by_param]
        # Off first, so an outfit that replaces another isn't switched off again.
        chosen.sort(key=lambda change: bool(change[1]))
        wanted = {extra["address"]: (extra, value) for control, value in chosen
                  for extra in targets(control)[1:]}
        # What the preset says itself wins over something that only tags along.
        wanted.update({control["address"]: (control, value) for control, value in chosen})
        changes = sorted(wanted.values(), key=lambda change: bool(change[1]))
        kinds = {"Float": float, "Int": int}
        return [(c, self.flipped(c, kinds.get(c["type"], bool)(v))) for c, v in changes]

    def preset_names(self):
        """Every preset there is, on any avatar, once each."""
        found = {p["name"].casefold(): p["name"] for p in self.global_presets()}
        folder = os.path.join(self.data, "avatars")
        for file in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
            if file.endswith(".json"):
                for preset in self.own_presets(file[:-5]):
                    found.setdefault(preset["name"].casefold(), preset["name"])
        return sorted(found.values(), key=str.lower)

    def apply_steps(self, name, steps, controls=None):
        """Set several controls at once. Returns (worked, message)."""
        with self.lock:
            changes = self.changes_for(steps, controls)
            self.remember(changes)
            for control, value in changes:
                self.send(control, value)
            if not changes:
                return False, self.note(f"Preset {name} has nothing to change on this avatar")
            return True, self.note(f"Preset {name} \u2192 {len(changes)} changes")

    def press_preset(self, avatar_id, name, steps, extras=None):
        """A click in the window. Returns {"ok", "message"} for the button.

        extras is {param: what else it changes} as on screen, saved or not.
        """
        with self.lock:
            if not self.avatar or self.avatar["id"] != avatar_id:
                return {"ok": False, "message": "Wear this avatar first"}
            controls = None
            if isinstance(extras, dict):
                controls = [{**c, "extra": extras.get(c["param"], c.get("extra"))} for c in self.controls]
                self.find_extras(self.avatar, controls, {c["param"]: c for c in self.controls},
                                 self.build_controls(self.avatar))
            worked, message = self.apply_steps(name, steps, controls)
            known = {c["param"] for c in self.controls}
            skipped = sum(s["param"] not in known for s in clean_steps(steps))
            if skipped:  # typically a control you added and haven't saved
                message = f"Skipped {skipped} not saved yet. Press Save, then Try"
            return {"ok": worked and not skipped, "message": message}

    def current_values(self, avatar_id):
        """What the worn avatar has on right now, else None."""
        with self.lock:
            if not self.avatar or self.avatar["id"] != avatar_id:
                return None
            return {c["param"]: self.shown(c)
                    for c in self.controls if c["address"] in self.values}

    def readings(self, avatar_id):
        """address -> raw value for the worn avatar, else None. Only for showing."""
        with self.lock:
            if not self.avatar or self.avatar["id"] != avatar_id:
                return None
            return dict(self.values)

    # ---------- picking a toggle by flipping it in game ----------
    def start_picking(self, avatar_id, known=()):
        """Watch for what you flip in VRChat. Returns why it can't, or "".

        known is what the window's list holds, to notice it has gone out of date.
        """
        with self.lock:
            if not self.avatar or self.avatar["id"] != avatar_id:
                return "Wear this avatar in VRChat first."
            if not set(known) <= {p["address"] for p in self.avatar["params"]}:
                return ("This avatar was re-uploaded since you opened it. Press Cancel, then “Edit toggles” "
                        "on the Avatars page to load it again.")
            now = self.clock()
            # Already moving before you asked (face tracking, say), so not what you're picking.
            # Without port 9001 changes are only seen every 3 s, so look back further.
            span = 10 if self.status["port"] else 5
            noisy = {address for address, times in self.restless.items()
                     if len(times) == times.maxlen and now - times[0] < span}
            self.picking = {"avatar": avatar_id, "noisy": noisy, "found": []}
            return ""

    def picked_up(self, avatar_id):
        """Addresses VRChat has changed since, newest first. None once it's stopped looking."""
        with self.lock:
            if not self.picking or self.picking["avatar"] != avatar_id:
                return None
            return self.picking["found"][::-1]

    def stop_picking(self):
        with self.lock:
            self.picking = None

    def noticed(self, address, old, new):
        """A value from VRChat. Repeats, and echoes of what we sent, aren't changes."""
        # Measured from the last counted value, so a slider moved slowly still adds up.
        last = self.counted.get(address, old)
        ours = self.clock() - self.sent_at.get(address, float("-inf")) < 2
        if not ours and last is not None and abs(float(last) - float(new)) <= actions.SAME:
            self.counted[address] = last
            return
        self.counted[address] = new
        if ours:  # an echo, or an answer from just before it took
            return
        self.restless.setdefault(address, deque(maxlen=3)).append(self.clock())
        picking = self.picking
        if picking and address not in picking["noisy"] and address not in picking["found"]:
            picking["found"].append(address)

    # ---------- doing things ----------
    def send(self, control, value, manual=True):
        address = control["address"]
        if manual:
            self.game.forget(address)
        # VRChat echoes every real change. Silence means it didn't take.
        if control["type"] == "Bool" and self.values.get(address, value) != value:
            name = control.get("name") or names.describe(control["param"])
            self.awaiting[address] = (name, time.monotonic() + 4)
        self.sender.send(address, value, control["type"])
        self.values[address] = self.counted[address] = value
        self.sent_at[address] = self.clock()
        self.stamps[address] = time.monotonic()

    def set_control(self, control, action):
        """Returns (worked, message for the Activity page)."""
        with self.lock:
            kind = control["type"]
            if action == "flip":
                current = self.shown(control)
                if current is None:
                    message = f'Can\'t flip {control["name"]} yet: say "on" or "off" once'
                    return False, self.note(message)
                action = not current
            value = action
            if kind == "Int" and isinstance(action, bool):
                value = 1 if action else 0
            changes = [(each, self.flipped(each, value)) for each in targets(control)]
            self.remember(changes)
            for each, sent in changes:
                self.send(each, sent)
            if kind == "Float":
                shown = f"{round(value * 100)}%"
            elif kind == "Int" and not isinstance(action, bool):
                shown = str(value)
            else:
                shown = "On" if value else "Off"
            return True, self.note(f'{control["name"]} \u2192 {shown}')

    # ---------- undo ----------
    def remember(self, changes):
        """Note what [(control, new value)] is about to overwrite."""
        old, unknown = {}, []
        for control, value in changes:
            current = self.values.get(control["address"])
            if current is None:
                unknown.append(control["name"])
            elif abs(float(current) - float(value)) > 0.005:
                old[control["address"]] = (control, current)
        self.watching = None
        if old:  # a command that changes nothing isn't worth undoing
            self.history.append(("set", old))
            # Just long enough for the avatar's own reactions, not your next click.
            self.watching = (old, time.monotonic() + 0.5)
        elif unknown:  # or "undo" would take back something older instead
            self.history.append(("unknown", ", ".join(list(dict.fromkeys(unknown))[:4])))
        del self.history[:-20]

    def undo(self):
        """Put back what the last command changed. Say it again to go further back."""
        with self.lock:
            if not self.history:
                return False, self.note("Nothing to undo")
            kind, what = self.history.pop()
            self.watching = None
            if kind == "wear":
                return self.wear(what, undoable=False)
            if kind in actions.GAME_STEPS:
                worked, message = self.game.undo(kind, what)
                return worked, self.note(f"Undo \u2192 {message}" if worked else message)
            if kind == "unknown":
                return False, self.note(f"Can't undo that: {what} wasn't known beforehand")
            changes = sorted(what.values(), key=lambda change: bool(change[1]))
            for control, value in changes:
                self.send(control, value)
            undone = list(dict.fromkeys(control["name"] for control, _ in changes))
            shown = ", ".join(undone[:4])
            more = f" and {len(undone) - 4} more" if len(undone) > 4 else ""
            return True, self.note(f"Undo \u2192 {shown}{more}")

    def press(self, avatar_id, param, value):
        """A click in the window. Ignored if the avatar has changed since it was drawn."""
        with self.lock:
            if self.avatar and self.avatar["id"] == avatar_id:
                for control in self.controls:
                    if control["param"] == param:
                        return self.set_control(control, value)[1]
        return None

    def test_param(self, avatar_id, param, extra=()):
        """Switch something, or switch it back, to find out what it does.

        extra is whatever else the control changes, so they can be tried together.
        """
        with self.lock:
            if not self.avatar or self.avatar["id"] != avatar_id:
                return "Wear this avatar first"
            by_param = {p["param"]: p for p in self.avatar["params"]}
            item = by_param.get(param)
            if item is None:
                return "Not found"
            found = {c["param"]: c for c in self.toggles(self.avatar)}
            named = self.build_controls(self.avatar)  # your names decide which way round
            mine = {c["param"]: c for c in named}
            control = {"param": param, "name": "", "type": item["type"], "extra": list(extra)}
            self.find_extras(self.avatar, [control], found, named)
            control.update(item, inverted=bool(mine.get(param, found.get(param, {})).get("inverted")))
            kind, current = item["type"], self.values.get(item["address"])
            if item["address"] in self.tested:  # everything goes back to what it had
                changes = self.tested.pop(item["address"])
            else:
                if kind == "Bool":
                    on = True if current is None else not self.flipped(control, current)
                    changes = [(each, self.flipped(each, on)) for each in targets(control)]
                else:
                    high = 1 if kind == "Int" else 1.0
                    value = 0 * high if (current or 0) > high / 2 else high
                    changes = [(each, value) for each in targets(control)]
                before = []
                for each, value in changes:
                    was = self.values.get(each["address"])
                    before.append((each, was if was is not None else (not value if kind == "Bool" else 0)))
                self.tested[item["address"]] = before
            for each, value in changes:
                self.send(each, value)
            return "Sent"

    def note(self, result, said=None):
        with self.lock:
            self.log.insert(0, {"time": time.strftime("%H:%M:%S"),
                                "said": said or "", "result": result})
            del self.log[50:]
        return result

    def hear(self, heard, version=None, began=None):
        """Act on a recognised sentence. Returns True if a command ran.

        began is when you started saying it.
        """
        with self.lock:
            if not self.settings["listening"]:
                return False
            if version is not None and version != self.version:
                return False  # heard for a previous avatar or setting
            woke, rest = commands.strip_wake(heard, self.settings["wake"])
            stay, now = self.settings["mode"] == "stay", time.time()
            # What you started in time counts, even if it finished just after.
            said = now if began is None or now - began > 10 else began
            if not woke and not (stay and said < self.awake_until):
                return False
            # These are only ours while nothing of yours is called the same.
            own = (rest in (commands.STOP, commands.STAY, commands.STAY_OFF)
                   and rest not in self.taken_phrases() and rest not in self.game_commands()) and rest
            if own in (commands.STAY, commands.STAY_OFF) and self.settings["stay_commands"]:
                self.heard = heard
                self.set_stay(own == commands.STAY, heard)
                return True
            if woke and stay:
                if not self.window_open and own != commands.STOP:
                    self.note("Started listening", said=heard)
                self.listen_on()
            if not rest:
                if woke and self.settings["mode"] == "stay":
                    self.chime("heard")  # only here does it go on to take a bare command
                return False
            if stay and own == commands.STOP:
                self.heard = heard
                self.stop_waiting(said=heard)
                return True
            private = self.game.private(rest)  # asked first: undo forgets what it undid
            worked = self.carry_out(rest, heard)
            # A sent message proves nothing while VRChat can't be found.
            reachable = self.status["game"] or self.game_seen
            self.chime(("done" if worked else "failed") if reachable else "error")
            if worked and reachable and not private:
                self.game.announce(self.log[0]["result"])
            return worked

    def carry_out(self, rest, heard):
        """What came after the wake word. True if it was done."""
        with self.lock:
            if rest == commands.UNDO:
                self.heard = heard
                worked, _ = self.undo()
                self.log[0]["said"] = heard
                return worked
            target = commands.wear_table(self.voice_names, self.previous)[0].get(rest)
            if target:
                self.heard = heard
                sent, _ = self.wear(target)
                if self.log:
                    self.log[0]["said"] = heard
                return sent
            found = commands.table(self.controls, self.presets)[0].get(rest)
            if not found:
                extra = self.game_commands().get(rest)
                if not extra:
                    return False
                self.heard = heard
                worked, _ = self.game.do(*extra)
                self.log[0]["said"] = heard
                return worked
            self.heard = heard
            target, action = found
            if action == "apply":
                worked, _ = self.apply_steps(target["name"], target["steps"])
            else:
                worked, _ = self.set_control(target, action)
            self.log[0]["said"] = heard
            return worked

    def listen_on(self):
        """Start (or restart) taking commands without the wake word."""
        wait = min(max(self.settings["wait"], 1), 30)
        self.awake_until = float("inf") if self.settings["forever"] else time.time() + wait
        self.window_open = True

    def set_stay(self, on, heard):
        """"Stay awake" and "stay awake off", said out loud."""
        was_open = self.window_open
        self.settings["mode"] = "stay" if on else "each"
        self.save_settings()
        self.invalidate()  # which sentences to listen for depends on the mode
        if on:
            self.listen_on()
            self.note("Stay awake on, started listening", said=heard)
            self.chime("heard")
        else:
            self.stop_waiting(announce=False)
            self.note("Stay awake off", said=heard)
            self.chime("asleep" if was_open else "done")

    def stop_waiting(self, announce=True, said=None):
        """The end of stay-awake: the wake word is needed again."""
        with self.lock:
            was_open, self.window_open, self.awake_until = self.window_open, False, 0.0
            if was_open and announce:
                self.note("Stopped listening", said=said)
                self.chime("asleep")

    def tick(self, speaking=False):
        """Called as audio comes in, to notice when the wait has run out."""
        with self.lock:
            late = time.time() - self.awake_until
            # Not on top of something you're still saying, unless that goes on and on.
            if self.window_open and late >= 0 and (not speaking or late > 5):
                self.stop_waiting()

    def chime(self, name):
        """Play a feedback sound, if you've switched that one on."""
        if self.settings["sound_" + name]:
            self.sound(name)

    def missed(self, version=None):
        """Your wake word, then something it didn't understand. Never runs anything."""
        with self.lock:
            if not self.settings["listening"] or (version is not None and version != self.version):
                return
            if self.settings["sound_failed"]:
                wake = self.settings["wake"]
                self.note("Didn't catch what came after the wake word", said=wake + " \u2026")
                self.chime("failed")

    def taken_phrases(self):
        """What your toggles, presets and avatar names already claim."""
        with self.lock:
            table, clashes = commands.table(self.controls, self.presets)
            taken = (set(table) | clashes | {commands.UNDO}
                     | set(commands.wear_table(self.voice_names, self.previous)[0]))
            if self.settings["mode"] == "stay":
                # A preset "computer unmute", said while awake, would also read as "unmute".
                wake = names.spoken(self.settings["wake"]) + " "
                taken |= {p[len(wake):] for p in taken if p.startswith(wake)}
            return taken

    def game_commands(self):
        """VRChat's own commands, minus any phrase that already means something of yours."""
        with self.lock:
            taken = self.taken_phrases()
            return {p: what for p, what in self.game.phrases().items() if p not in taken}

    def vocabulary(self):
        """Every sentence the recognizer should listen for."""
        with self.lock:
            phrases = list(commands.table(self.controls, self.presets)[0])
            phrases += commands.wear_table(self.voice_names, self.previous)[0]
            phrases.append(commands.UNDO)
            if self.settings["mode"] == "stay":
                phrases.append(commands.STOP)
            if self.settings["stay_commands"]:
                phrases += [commands.STAY, commands.STAY_OFF]
            phrases += self.game_commands()
            wake = names.spoken(self.settings["wake"])
            full = [wake] + [f"{wake} {p}" for p in phrases]
            if self.settings["mode"] == "stay":
                full += phrases
            return full

    # ---------- listening to the game ----------
    def on_message(self, address, value):
        if address == "/avatar/change":
            self.changed_at = time.monotonic()
            self.notice = ""  # a switch happened, so any old complaint is stale
            self.files = vrchat.avatar_files()
            with self.lock:
                if self.pending and self.pending["id"] == value:
                    self.note(f'Now wearing {self.pending["name"]}')
                    self.pending = None
            # If VRChat hasn't written the file yet, poll_game tries again.
            self.switch(value, fresh=True)
        elif address.startswith("/avatar/parameters/"):
            with self.lock:
                self.watch(address, value)
                self.game.changed(address, self.values.get(address), value)
                self.noticed(address, self.values.get(address), value)
                self.values[address] = value
                self.stamps[address] = time.monotonic()
                if self.awaiting.pop(address, None):
                    self.notice = ""
                self.game.react([self.game.saw(address, value)])
        elif address in (actions.HEIGHT, actions.ALLOWED):
            with self.lock:
                self.values[address] = value
                self.stamps[address] = time.monotonic()
        elif address.startswith("/usercamera/"):
            with self.lock:
                self.game.saw(address, value)

    def watch(self, address, value):
        """Avatars often switch one thing off when another goes on. Undo that too."""
        if not self.watching or time.monotonic() > self.watching[1]:
            return
        old, previous = self.watching[0], self.values.get(address)
        if address in old or previous is None or previous == value:
            return
        for control in self.controls:
            if control["address"] == address and control["type"] != "Float":
                old[address] = (control, previous)

    def apply_poll(self, found, started, generation):
        """Use an OSCQuery answer, unless things moved on while we were asking."""
        if found is None or generation != self.generation:
            return
        avatar_id, values = found
        if not self.avatar or self.avatar["id"] != avatar_id:
            # Right after a change announcement the game can still report the old one.
            if time.monotonic() - self.changed_at < 10:
                return
            generation = self.switch(avatar_id, generation=generation)
        with self.lock:
            # The same avatar can be announced afresh while we're loading it.
            if generation == self.generation and self.avatar and self.avatar["id"] == avatar_id:
                fresh = {a: v for a, v in values.items() if self.stamps.get(a, 0) < started}
                for address, value in fresh.items():
                    if address.startswith("/avatar/parameters/") and not isinstance(value, str):
                        self.game.changed(address, self.values.get(address), value)
                        # A first look at a value says nothing about it having changed.
                        if address in self.values:
                            self.noticed(address, self.values[address], value)
                self.values.update(fresh)
                # Only once all of it is in, so an automatic preset sees how things really are.
                self.game.react([self.game.saw(address, value) for address, value in fresh.items()])
                self.check_reload(values)

    def listen(self):
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        while True:
            try:
                sock.bind(vrchat.LISTEN_ON)
                break
            except OSError:
                self.status["port"] = "Port 9001 is used by another app, so updates may lag."
                time.sleep(3)
        self.status["port"] = ""
        while True:
            try:
                message = vrchat.decode(sock.recv(65535))
                if message:
                    self.on_message(*message)
            except Exception as error:  # one bad packet must not stop updates
                self.note(f"Update from VRChat failed: {error}")

    def poll_game(self):
        while True:
            try:
                with self.lock:
                    avatar, generation = self.avatar, self.generation
                if avatar and not avatar["loaded"]:
                    self.switch(avatar["id"], generation=generation)
                generation, started = self.generation, time.monotonic()
                found = vrchat.query_game()
                self.status["game"] = found is not None
                self.game_presence(found is not None)
                self.apply_poll(found, started, generation)
                self.check_pending()
            except Exception as error:
                self.note(f"Couldn't read VRChat: {error}")
            time.sleep(3)

    def game_presence(self, here):
        """After a few silent checks VRChat has closed. One slow answer doesn't count."""
        self.misses = 0 if here else self.misses + 1
        if here:
            self.game_seen = True
        elif self.game_seen and self.misses == 3:
            self.game_seen = False
            with self.lock:
                self.game.gone()

    def start(self):
        self.repair_all()
        for job in (self.listen, self.poll_game):
            threading.Thread(target=job, daemon=True).start()
