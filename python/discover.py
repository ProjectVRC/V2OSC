"""Work out an avatar's toggles from the parameter list VRChat saves for it.

That list exists for any avatar worn with OSC on, but it isn't the menu itself,
so this keeps what looks like a toggle and drops the internal bookkeeping.
"""
import re
from collections import Counter

import names

# Toggle/, Radial/ and Button/ names are copies of real menu paths.
MENU_PARAM = re.compile(r"(Toggle|Radial|Button)/")
# Extra copies VRCFury makes: VF67_..., VF83_VF67_...
COPY_PREFIX = re.compile(r"^(VF\d+_)+")
ANY_PREFIX = re.compile(r"^(VF\d+_|VF_[A-Za-z0-9]{8}_)+")
NOISE = re.compile(
    r"/Latched$|_(IsPosed|IsGrabbed|Angle|Stretch|Squish)$|CollisionTag|TC_current|^OGB"
    r"|^pcs/(contact|local|output|satisfaction|reset)|^Go/|^FT/v2|^State/|^VFH/|^VF "
    r"|SyncData|SyncIndex|SyncPointer|_Driver|\$synthetic|[Cc]ontact|_CNST_|SPS_PLAYER_ID"
    r"|^APS_(Pose|Hand)|HasLoaded|RemoteModeActive|IsLocal|MuteSelf|InStation|Earmuffs"
    r"|IsOnFriendsList|VRMode|^(AFK|Seated|Grounded)$")
# "Lip Tracking Active" is just "Lip Tracking": on and off already say the rest.
STATUS_WORD = re.compile(r" (Active|Activated|Enable|Enabled|Disable|Disabled)$")
# Words that say nothing by themselves: such a toggle takes its menu's name.
# ("Off" and "Disable" are left out: the menu's name would then mean the opposite.)
FILLER = re.compile(r"(?i)(toggle|enable|enabled|active|activated|on|switch|button|bool|radial|slider)")
NOT_A_MENU = ("Other", "Main")  # no use as part of a name
GROUP_WORDS = {"aps": "APS", "mpb": "MPB", "pcs": "PCS", "sps": "SPS", "ft": "Face Tracking",
               "shf": "Shadow Field", "sh f": "Shadow Field"}


def _group(text):
    cleaned = names.clean(text, split=False) or text
    return GROUP_WORDS.get(cleaned.lower(), cleaned)


def _drop_status_words(controls):
    """Shorten names in place. A "Disabled" one then works the other way round."""
    def short(control):
        found = STATUS_WORD.search(control["name"])
        rest = control["name"][:found.start()] if found else ""
        return (rest, found.group(1)) if rest and rest != "Is" else (control["name"], "")

    taken = Counter((c["menu"], short(c)[0].lower()) for c in controls)
    for control in controls:
        name, word = short(control)
        # Keep the long name if the short one would mean two different things.
        if word and not control["main"] and taken[control["menu"], name.lower()] == 1:
            control.update(old_name=control["name"], name=name,
                           inverted=word.startswith("Disable"))


def untagged(param):
    """The parameter without VRCFury's tag, which differs between avatars and uploads."""
    return ANY_PREFIX.sub("", param)


def _numbers(controls):
    """Identical names in one menu get numbered so each can be told apart."""
    used = Counter()
    for control in controls:
        key = (control["menu"], control["name"].lower())
        used[key] += 1
        if used[key] > 1:
            control["name"] = f'{control["name"]} {used[key]}'


def meaningful(words):
    """False for "toggle", "enable two" and the like, which could be anything."""
    parts = words.split()
    while len(parts) > 1 and parts[-1] in names.number_words():
        parts.pop()
    return bool(parts) and not FILLER.fullmatch(" ".join(parts))


def _said(text):
    return names.spoken(text) or text.lower()


def _with_menus(menu, name, depth):
    """The name with the last `depth` menus in front, without saying a word twice."""
    parts = [part.strip() for part in menu.split("\u203a")][-depth:]
    if f"{_said(name)} ".startswith(f"{_said(parts[-1])} "):
        parts.pop()
    return " ".join(parts + [name])


def _shared_names(controls):
    """Groups that would be called the same although they sit in different menus."""
    groups = {}
    for control in controls:
        groups.setdefault(_said(control["name"]), []).append(control)
    return [[c for c in group if c["menu"] not in NOT_A_MENU] for group in groups.values()
            if len({c["menu"] for c in group}) > 1]


def _name_clearly(controls, menus):
    """Lay the naming rules and your menu renames over the plain names."""
    for control in controls:
        control["menu_was"] = control["menu"]  # what a menu rename is remembered under
        control["menu"] = menus.get(control["menu"], control["menu"])
        if FILLER.fullmatch(control["name"]) and control["menu"] not in NOT_A_MENU:
            control["name"] = control["menu"].split("\u203a")[-1].strip()
    plain = {id(control): control["name"] for control in controls}
    for group in _shared_names(controls):
        for control in group:
            control["name"] = _with_menus(control["menu"], plain[id(control)], 1)
    # "Left Arm" and "Right Arm" need one menu further up, if that's enough to part them.
    for depth in (2, 3):
        for group in _shared_names(controls):
            longer = [_with_menus(c["menu"], plain[id(c)], depth) for c in group]
            if len({_said(n) for n in longer}) == len({c["menu"] for c in group}):
                for control, name in zip(group, longer):
                    control["name"] = name
    # A loose entry can't share a real menu toggle's new name: the menu one keeps it.
    taken = {_said(c["name"]) for c in controls if c["menu"] not in NOT_A_MENU}
    for control in controls:
        if control["menu"] in NOT_A_MENU and _said(control["name"]) in taken:
            control["name"] += " 2"


def toggles(params, menus=None):
    """Controls in the order they should be shown: real menu paths first.

    menus is {menu: what you renamed it to}.
    """
    main, others = [], {}
    for param in params:
        path = param["param"]
        if MENU_PARAM.match(path):
            if not path.endswith("/Latched"):
                label = path.split("/")[-1]
                main.append({**param, "label": label, "menu": names.menu_of(path),
                             "name": names.clean(path) or label, "main": True})
            continue
        # Only on/off switches: a number without its menu means nothing by voice.
        if param["type"] != "Bool":
            continue
        copyless = COPY_PREFIX.sub("", path)
        if NOISE.search(copyless) or MENU_PARAM.match(copyless):
            continue
        # Of several copies of one toggle, keep the one with the shortest prefix.
        if copyless not in others or len(path) < len(others[copyless]["param"]):
            others[copyless] = param

    # "APS_HideBody" and friends share a system prefix, which makes a good group.
    plain = {key: ANY_PREFIX.sub("", key) for key in others}
    systems = Counter(name.split("_")[0] for name in plain.values()
                      if "_" in name and "/" not in name)
    rest = []
    for key, param in others.items():
        parts = [p for p in names.untag(plain[key]).split("/") if p]
        if not parts:
            continue
        label, folders = parts[-1], parts[:-1]
        head = label.split("_")[0]
        if not folders and "_" in label and systems[head] >= 3:
            folders, label = [head], label[len(head) + 1:]
        menu = " \u203a ".join(_group(f) for f in folders) or "Other"
        rest.append({**param, "label": label, "menu": menu,
                     "name": names.clean(label, split=False) or label, "main": False})

    rest.sort(key=lambda c: (c["menu"] == "Other", c["menu"].lower()))
    found = main + rest
    _drop_status_words(found)  # menu names (main) are the creator's own words
    # "was" is what earlier versions called it, to recognise names saved back then.
    before = [dict(control) for control in found]
    _numbers(before)
    for control, old in zip(found, before):
        control["was"] = old["name"]
    _name_clearly(found, menus or {})
    _numbers(found)
    return found
