"""Builds the program and the installer.   Run:  build\\venv\\Scripts\\python packaging\\build.py

Only the files named here go in, so nothing from data\\, designs\\ or your profile can.
"""
import glob
import os
import shutil
import subprocess
import sys
import sysconfig

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BUILD = os.path.join(ROOT, "build")
PROGRAM = os.path.join(BUILD, "dist", "V2OSC")
MODEL = "vosk-model-en-us-0.22-lgraph"
WHISPER = "faster-whisper-base.en"
sys.path.insert(0, ROOT)
from version import VERSION  # noqa: E402


def find_inno():
    for base in (r"%LOCALAPPDATA%\Programs", "%ProgramFiles(x86)%", "%ProgramFiles%"):
        path = os.path.join(os.path.expandvars(base), "Inno Setup 6", "ISCC.exe")
        if os.path.isfile(path):
            return path
    raise SystemExit("Inno Setup 6 isn't installed")


def notices():
    """Licence texts of everything that ships with the program."""
    parts = [open(os.path.join(ROOT, "packaging", "notices.txt"), encoding="utf-8").read()]
    packages = sysconfig.get_path("purelib")
    files = [os.path.join(sys.base_prefix, "LICENSE.txt")]
    for info in sorted(glob.glob(os.path.join(packages, "*.dist-info"))):
        if os.path.basename(info).lower().startswith(("pip-", "pyinstaller", "setuptools", "altgraph", "av-",
                                                      "pefile", "pywin32_ctypes", "packaging")):
            continue  # used to build, not shipped
        files += sorted(f for f in glob.glob(os.path.join(info, "**", "*"), recursive=True)
                        if os.path.basename(f).upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")))
    files += glob.glob(os.path.join(packages, "_sounddevice_data", "**", "README*"), recursive=True)
    for path in files:
        if os.path.isfile(path):
            name = os.path.relpath(path, packages if path.startswith(packages) else sys.base_prefix)
            with open(path, encoding="utf-8", errors="replace") as handle:
                parts.append(f"\n{'=' * 70}\n{name}\n{'=' * 70}\n\n{handle.read()}")
    return "".join(parts)


def main():
    shutil.rmtree(os.path.join(BUILD, "dist"), ignore_errors=True)
    add = lambda source, target: ["--add-data", f"{os.path.join(ROOT, source)}{os.pathsep}{target}"]
    subprocess.run([sys.executable, "-m", "PyInstaller", "--noconfirm", "--clean", "--noconsole",
                    "--name", "V2OSC", "--icon", os.path.join(ROOT, "assets", "v2osc.ico"),
                    "--distpath", os.path.join(BUILD, "dist"), "--workpath", os.path.join(BUILD, "work"),
                    "--specpath", BUILD, "--collect-all", "vosk", "--exclude-module", "setuptools",
                    "--collect-all", "faster_whisper", "--collect-all", "ctranslate2",
                    "--exclude-module", "av",  # secondtry.py stands in an empty one
                    "--exclude-module", "hf_xet",  # only speeds up downloads, and nothing is downloaded
                    *add("ui", "ui"), *add("assets", "assets"), *add(os.path.join("model", MODEL), f"model/{MODEL}"),
                    *add(os.path.join("model", WHISPER), f"model/{WHISPER}"),
                    os.path.join(ROOT, "app.py")], check=True, cwd=ROOT)
    with open(os.path.join(PROGRAM, "THIRD_PARTY_LICENSES.txt"), "w", encoding="utf-8") as handle:
        handle.write(notices())
    shutil.copy(os.path.join(os.path.dirname(ROOT), "LICENSE"), os.path.join(PROGRAM, "LICENSE.txt"))
    subprocess.run([find_inno(), f"/DVersion={VERSION}", os.path.join(ROOT, "packaging", "V2OSC.iss")], check=True)


if __name__ == "__main__":
    main()
