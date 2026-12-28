"""Which sentences can be said, and what each one means."""
import re
from collections import Counter

from names import number_words, spoken

NUMBERS = number_words()
STOP = "stop listening"  # ends stay-awake early
STAY, STAY_OFF = "stay awake", "stay awake off"  # switch that mode on and off
UNDO = "undo"  # "computer, undo"


def table(controls, presets=()):
    """phrase (without wake word) -> (control, action). Also returns clashing phrases."""
    result, clashes = {}, set()

    def add(phrase, control, action):
        if phrase in result and (result[phrase][0] is not control or result[phrase][1] != action):
            clashes.add(phrase)
        else:
            result[phrase] = (control, action)

    usable = [c for c in controls if c.get("use", True)]
    shared = Counter(spoken(c["name"]) for c in usable)
    for control in usable:
        words = [control["name"], *control.get("also", [])]
        if shared[spoken(control["name"])] > 1:  # "computer, feet left"
            group = control.get("menu", "").split("\u203a")[-1]
            words.append(f'{group} {control["name"]}')
        for word in filter(None, (spoken(w) for w in words)):
            if control["type"] in ("Float", "Int"):
                # "tone fifty", "tone to fifty", "set tone to fifty percent"
                for number, value in NUMBERS.items():
                    # "two" and "to" sound the same, so either one means two.
                    forms = [number, number[:-3] + "to"] if number.endswith("two") else [number]
                    for said in (f"{word}{link} {form}" for form in forms for link in ("", " to")):
                        for phrase in (said, f"set {said}") if " to " in said else (said,):
                            if control["type"] == "Float":
                                add(phrase, control, value / 100)
                                add(f"{phrase} percent", control, value / 100)
                            else:
                                add(phrase, control, value)  # a whole-number choice, sent as is
            if control["type"] == "Float":
                add(f"{word} off", control, 0.0)
                add(f"{word} max", control, 1.0)
            else:
                add(f"{word} on", control, True)
                add(f"{word} off", control, False)
                add(word, control, "flip")
    # A preset is said by its name alone: "computer, beach".
    for preset in presets:
        for word in filter(None, (spoken(w) for w in [preset["name"], *preset.get("also", [])])):
            add(word, preset, "apply")
    # A phrase that could mean two things does nothing rather than guess.
    for phrase in clashes:
        result.pop(phrase, None)
    return result, clashes


def clashing_names(clashes):
    """'glasses on', 'glasses off' -> ['glasses']."""
    numbers = "|".join(sorted(NUMBERS, key=len, reverse=True))
    ending = re.compile(rf"(?: to)? (?:{numbers}|(?:[a-z]+ty )?to)(?: percent)?$| (?:on|off|max)$")
    found = set()
    for phrase in clashes:
        name = ending.sub("", phrase)
        if name.startswith("set ") and f"{name[4:]} " in phrase and " to " in phrase:
            name = name[4:]
        found.add(name)
    return sorted(found)


def wear_table(voice_names, previous):
    """phrase -> avatar id. Only avatars you've given a voice name can be picked."""
    result, clashes = {}, set()
    for avatar_id, words in voice_names.items():
        for word in filter(None, (spoken(w) for w in words)):
            for phrase in (f"wear {word}", f"switch to {word}"):
                if result.get(phrase, avatar_id) != avatar_id:
                    clashes.add(phrase)
                result[phrase] = avatar_id
    for phrase in clashes:
        result.pop(phrase, None)
    if previous:
        result["switch back"] = previous
    return result, clashes


def strip_wake(heard, wake):
    """Return (had_wake_word, rest)."""
    wake = spoken(wake)
    if heard == wake:
        return True, ""
    if heard.startswith(wake + " "):
        return True, heard[len(wake) + 1:]
    return False, heard
