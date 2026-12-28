"""Downloads the speech models into model\\.   Run:  python scripts/fetch_models.py

They are too big to keep in the repository. Each download is checked against a known
fingerprint. Add --no-whisper to skip the optional "second try" model.
"""
import hashlib
import os
import shutil
import sys
import tempfile
import urllib.request
import zipfile

MODELS = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "model")

VOSK = "vosk-model-en-us-0.22-lgraph"  # Apache 2.0, by Alpha Cephei
VOSK_URL = f"https://alphacephei.com/vosk/models/{VOSK}.zip"
VOSK_FILES = {
    "am/final.mdl": "c8586dfa7f571b8b01bac8217ef96493690c65aa512b72e6ce5acde39c262afe",
    "graph/HCLr.fst": "96981cf4a3d5fe9e8f4a5205b681fadec0e85221972c929192b121a9f7e7c175",
    "graph/Gr.fst": "0edf01f3582de257e89415cd508c21790bb6f0e820e743d87adcafd2bcbd9545",
}

WHISPER = "faster-whisper-base.en"  # MIT, by OpenAI, converted by Systran
WHISPER_URL = f"https://huggingface.co/Systran/{WHISPER}/resolve/3d3d5dee26484f91867d81cb899cfcf72b96be6c"
WHISPER_FILES = {
    "model.bin": "2a166925539a16005f14ff328359f9b9adb9dc4fb631bb3b227526862e93e2ef",
    "config.json": "f3bc3821e9fc76a27bae538e11ae5b677dcdd352b4600429ce7951d398569aeb",
    "tokenizer.json": "929c5252409436dce1b38a75d1abbcb5e132d170d8e324e4e04ed915fa2d22df",
    "vocabulary.txt": "ff77588746d3a2595d32ab5b69ffd7b95ce2441ac57533cb66fc3eb575a115cf",
}


def matches(folder, files):
    for name, wanted in files.items():
        path = os.path.join(folder, name)
        if not os.path.isfile(path):
            return False
        digest = hashlib.sha256()
        with open(path, "rb") as handle:
            for block in iter(lambda: handle.read(1 << 20), b""):
                digest.update(block)
        if digest.hexdigest() != wanted:
            return False
    return True


def download(url, path):
    print("Downloading", url)
    request = urllib.request.Request(url, headers={"User-Agent": "V2OSC-fetch-models"})
    with urllib.request.urlopen(request, timeout=60) as response, open(path, "wb") as out:
        shutil.copyfileobj(response, out, 1 << 20)


def install(name, files, fetch):
    """Download into a temporary folder, check it, and only then put it in place."""
    target = os.path.join(MODELS, name)
    if matches(target, files):
        print(name, "is already there")
        return
    os.makedirs(MODELS, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=MODELS) as temp:
        folder = fetch(temp)
        if not matches(folder, files):
            raise SystemExit(f"{name}: the download doesn't match the expected files. Nothing was installed.")
        shutil.rmtree(target, ignore_errors=True)
        os.rename(folder, target)
    print(name, "installed")


def fetch_vosk(temp):
    archive = os.path.join(temp, VOSK + ".zip")
    download(VOSK_URL, archive)
    with zipfile.ZipFile(archive) as bundle:
        bundle.extractall(temp)
    return os.path.join(temp, VOSK)


def fetch_whisper(temp):
    folder = os.path.join(temp, WHISPER)
    os.makedirs(folder)
    for name in WHISPER_FILES:
        download(f"{WHISPER_URL}/{name}", os.path.join(folder, name))
    return folder


if __name__ == "__main__":
    install(VOSK, VOSK_FILES, fetch_vosk)
    if "--no-whisper" not in sys.argv[1:]:
        install(WHISPER, WHISPER_FILES, fetch_whisper)
