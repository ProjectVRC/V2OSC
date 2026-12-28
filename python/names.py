"""Turn menu paths into short names, using fixed rules only (no AI)."""
import re

# Words that rules alone can't guess. Keys are the lower-case cleaned name.
WORD_LIST = {
    "c eyes": "Eye Color",
    "furcoat": "Fur Coat",
    "physbones": "Phys Bones",
    "sps plug": "Plug",
}


def untag(text):
    """Remove Unity colour tags, also the way VRChat writes them: -color=#FF0000-."""
    text = re.sub(r"<[^>]*>", "", text)
    return re.sub(r"-color=#?\w+-|--color-", "", text)


def clean(label, split=True):
    """'(s-b)ShoulderPadL' -> 'Shoulder Pad Left'."""
    text = untag(label).rstrip("/")
    if split:  # a parameter path: only its last part is the name
        text = text.split("/")[-1]
    text = re.sub(r"^(VF\d*_)+", "", text)               # VRCFury prefixes
    text = re.sub(r"^(\([^)]*\)|[A-Za-z]:)\s*", "", text)  # creator tags
    text = re.sub(r"(?<=[a-z])(?=[A-Z])", " ", text)     # split joined words
    text = re.sub(r"(?<=[A-Za-z])(?=\d)", " ", text)     # Top2 -> Top 2
    text = text.replace("'", "").replace("\u2019", "")
    text = re.sub(r"[^A-Za-z0-9&+]+", " ", text).strip()
    words = text.split()
    if len(words) > 1 and words[-1] in ("L", "R"):
        words[-1] = "Left" if words[-1] == "L" else "Right"
    name = " ".join(w[:1].upper() + w[1:].lower() for w in words)
    return WORD_LIST.get(name.lower(), name)


def menu_of(path):
    """'Toggle/TOP Menu/Dress' -> 'Top'."""
    parts = untag(path).split("/")
    if len(parts) < 3:
        return "Other"
    menu = re.sub(r"(?i)[\s_]*menu$", "", parts[-2].replace("_", " ")).strip()
    menu = re.sub(r"(?i)^.*main$", "Main", menu)
    return " ".join(w.capitalize() for w in menu.split()) or "Main"


def describe(path):
    """A readable label for any control: 'Top \u203a Mini Dress'."""
    parts = path.split("/")
    name = clean(parts[-1]) or parts[-1]
    if len(parts) < 2 or (len(parts) == 2 and parts[0] in ("Toggle", "Radial", "Button")):
        return name
    menu = menu_of(path) if len(parts) > 2 else clean(parts[0])
    return f"{menu} \u203a {name}" if menu else name


# For the "what it controls" list, which also offers an avatar's internal settings.
# Only for reading: toggle names, and so voice commands, don't use this.
MACHINE_PREFIX = re.compile(r"^(VF\d+_|VF_[A-Za-z0-9]{8}_)+")  # VRCFury's random codes
SPELLED = {"shf": "Shadow Field", "virtuallens2": "VirtualLens2", "vrcfury": "VRCFury",
           "gogoloco": "GoGo Loco", "hudf": "HUD F"}
CAPITALS = set("ao af aps pcs sps mpb ogb tps cn em tc lr pb hud ui vr vrc vrcft ue vf ik id fx uv ft wsd svrb jsrf".split())


def _word(word):
    low = word.lower()
    if low in SPELLED:
        return SPELLED[low]
    if low in CAPITALS:
        return word.upper()
    return word[:1].upper() + word[1:].lower()


def _readable(text):
    words = []
    # Dots stay inside version numbers such as 3.10.7.
    for token in re.sub(r"[^A-Za-z0-9&+.]+|(?<!\d)\.|\.(?!\d)", " ", text).replace("&", " & ").split():
        if token.lower() not in SPELLED:
            token = re.sub(r"(?<=[a-z])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])", " ", token)
            token = re.sub(r"(?<=[A-Za-z]{2})(?=\d)", " ", token)
        words += [token] if token.lower() in SPELLED else token.split()
    if len(words) > 1 and words[-1] in ("L", "R"):
        words[-1] = "Left" if words[-1] == "L" else "Right"
    return " ".join(_word(w) for w in words)


def choice_label(path):
    """'VF_ab8SEODi_Contact Shadow/Quality' -> 'Contact Shadow \u203a Quality'."""
    if re.match(r"(Toggle|Radial|Button)/", path):
        return describe(path)  # the avatar's own menu wording
    parts = untag(MACHINE_PREFIX.sub("", path)).split("/")
    return " \u203a ".join(filter(None, (_readable(p) for p in parts))) or path


ONES = ("zero one two three four five six seven eight nine ten eleven twelve thirteen "
        "fourteen fifteen sixteen seventeen eighteen nineteen").split()
TENS = "twenty thirty forty fifty sixty seventy eighty ninety".split()


def number_words():
    """Spoken number -> value, for 0 to 100."""
    table = {w: i for i, w in enumerate(ONES)}
    for i, tens in enumerate(TENS):
        base = (i + 2) * 10
        table[tens] = base
        for j in range(1, 10):
            table[f"{tens} {ONES[j]}"] = base + j
    table.update({"one hundred": 100, "hundred": 100, "a hundred": 100, "full": 100, "half": 50})
    return table


def spoken(text):
    """Make text match what the recognizer outputs: lower-case words, no digits."""
    text = text.lower().replace("'", "").replace("\u2019", "").replace("&", " and ")
    numbers = {str(v): w for w, v in reversed(list(number_words().items()))}
    words = []
    for token in re.findall(r"[a-z]+|\d+", text):
        words.append(numbers.get(token, token))
    return " ".join(words)
