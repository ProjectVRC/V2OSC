"""Fails if the built program mentions the developer's computer or avatars.

Run after build.py:  build\\venv\\Scripts\\python packaging\\check_private.py
"""
import getpass
import marshal
import os
import sys

from PyInstaller.archive.readers import CArchiveReader

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PROGRAM = os.path.join(ROOT, "build", "dist", "V2OSC")


def private_words():
    """Taken from this computer, so none of them are written down here."""
    words = {getpass.getuser(), os.path.expanduser("~"), ROOT}
    avatars = os.path.join(ROOT, "data", "avatars")
    words |= {name[:-5] for name in os.listdir(avatars)} if os.path.isdir(avatars) else set()
    osc = os.path.join(ROOT, "data", "osc_backup")
    words |= set(os.listdir(osc)) if os.path.isdir(osc) else set()
    words |= {w.replace("\\", "/") for w in words}
    return [w.lower() for w in words if len(w) > 3]


def contents():
    """(name, bytes) for every file, and for the code packed inside the program."""
    for folder, dirs, files in os.walk(PROGRAM):
        if "model" in dirs:
            dirs.remove("model")  # the public speech model: its dictionary has every kind of word
        for name in files:
            path = os.path.join(folder, name)
            with open(path, "rb") as handle:
                yield os.path.relpath(path, PROGRAM), handle.read()
    archive = CArchiveReader(os.path.join(PROGRAM, "V2OSC.exe"))
    for entry in archive.toc:
        if entry.endswith(".pyz"):
            packed = archive.open_embedded_archive(entry)
            for module in packed.toc:
                code = packed.extract(module)
                if code is not None:
                    yield f"{entry}:{module}", marshal.dumps(code)
        else:
            data = archive.extract(entry)
            yield f"V2OSC.exe:{entry}", data if isinstance(data, bytes) else marshal.dumps(data)


def main():
    words, found, count = private_words(), [], 0
    for name, data in contents():
        count += 1
        low = data.lower()
        found += [(name, w) for w in words if w.encode() in low or w.encode("utf-16-le") in low]
    for name, word in found[:30]:
        print(f"{name}: contains {word}")
    print(f"checked {count} files for {len(words)} private words, {len(found)} matches")
    sys.exit(1 if found else 0)


if __name__ == "__main__":
    main()
