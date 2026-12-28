"""Talking to VRChat: OSC, OSCQuery, avatar files and VRCX thumbnails. All local."""
import base64
import glob
import http.client
import json
import math
import os
import re
import shutil
import socket
import sqlite3
import struct
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

import psutil

from version import CONTACT, VERSION

SEND_TO = ("127.0.0.1", 9000)
LISTEN_ON = ("127.0.0.1", 9001)
OSC_DIR = os.path.expandvars(r"%USERPROFILE%\AppData\LocalLow\VRChat\VRChat\OSC")
VRCX_FOLDER = os.path.expandvars(r"%APPDATA%\VRCX")


# ---------- OSC packets ----------
def _pad(data):
    data += b"\0"
    return data + b"\0" * (-len(data) % 4)


def encode(address, value, kind):
    head = _pad(address.encode("utf-8"))
    if kind == "String":
        return head + _pad(b",s") + _pad(str(value).encode("utf-8"))
    if kind == "Bool":
        return head + _pad(b",T" if value else b",F")
    if kind == "Chat":  # value is (text, notification sound); True means send it now
        text, sound = value
        return head + _pad(b",sT" + (b"T" if sound else b"F")) + _pad(text.encode("utf-8"))
    if kind == "Int":
        return head + _pad(b",i") + struct.pack(">i", int(value))
    return head + _pad(b",f") + struct.pack(">f", float(value))


def _string(data, start):
    end = data.index(b"\0", start)
    return data[start:end].decode("utf-8", "replace"), (end // 4 + 1) * 4


def decode(data):
    """(address, value) for a single-argument message, else None."""
    try:
        address, pos = _string(data, 0)
        tags, pos = _string(data, pos)
        tag = tags[1:2]
        if tag in ("T", "F"):
            return address, tag == "T"
        if tag == "i":
            return address, struct.unpack_from(">i", data, pos)[0]
        if tag == "f":
            value = struct.unpack_from(">f", data, pos)[0]
            return (address, value) if math.isfinite(value) else None
        if tag == "s":
            return address, _string(data, pos)[0]
    except (ValueError, struct.error):
        pass
    return None


class Sender:
    def __init__(self):
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)

    def send(self, address, value, kind):
        self.sock.sendto(encode(address, value, kind), SEND_TO)


# ---------- web requests only go where we meant them to ----------
class _Redirects(urllib.request.HTTPRedirectHandler):
    def __init__(self, allowed):
        self.allowed = allowed

    def redirect_request(self, request, fp, code, message, headers, address):
        if not self.allowed(address):
            return None  # urllib then reports it as a failed request
        return super().redirect_request(request, fp, code, message, headers, address)


def vrchat_address(url):
    parts = urllib.parse.urlparse(url)
    return parts.scheme == "https" and (parts.hostname or "").endswith(".vrchat.cloud")


# ---------- OSCQuery: ask the running game what's loaded right now ----------
def query_game():
    """(avatar_id, {address: value}) from a running VRChat, else None.

    Only the avatar's and the camera's values are kept.
    """
    try:
        pids = {p.pid for p in psutil.process_iter(["name"])
                if (p.info["name"] or "").lower() == "vrchat.exe"}
        if not pids:
            return None
        ports = {c.laddr.port for c in psutil.net_connections("tcp")
                 if c.pid in pids and c.status == psutil.CONN_LISTEN}
    except psutil.Error:
        return None
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), _Redirects(lambda url: False))
    for port in ports:
        try:
            with opener.open(f"http://127.0.0.1:{port}/", timeout=1) as reply:
                tree = json.load(reply)
        except (OSError, ValueError):
            continue
        values = {}

        def walk(node):
            if not isinstance(node, dict):
                return
            if node.get("VALUE") and str(node.get("FULL_PATH")).startswith(("/avatar/", "/usercamera/")):
                value = node["VALUE"][0]
                if isinstance(value, (bool, int, str)) or isinstance(value, float) and math.isfinite(value):
                    values[node.get("FULL_PATH")] = value
            for child in node.get("CONTENTS", {}).values():
                walk(child)

        walk(tree)
        avatar = values.pop("/avatar/change", None)
        if avatar:
            return avatar, values
    return None


# ---------- avatar files VRChat writes ----------
def all_avatar_files():
    return glob.glob(os.path.join(OSC_DIR, "*", "Avatars", "*.json"))


def avatar_files():
    """avatar_id -> newest config file."""
    found = {}
    for path in all_avatar_files():
        key = os.path.basename(path)[:-5]
        if key not in found or os.path.getmtime(path) > os.path.getmtime(found[key]):
            found[key] = path
    return found


def read_avatar(path):
    """Raises ValueError for anything that isn't a usable avatar file."""
    with open(path, encoding="utf-8-sig") as handle:
        data = json.load(handle)
    if not isinstance(data, dict) or not isinstance(data.get("parameters"), list):
        raise ValueError("not an avatar file")
    params = []
    for item in data["parameters"]:
        if not isinstance(item, dict) or not isinstance(item.get("name"), str):
            continue
        entry = item.get("input")
        if not isinstance(entry, dict) or entry.get("type") not in ("Bool", "Int", "Float"):
            continue
        address = entry.get("address")
        if isinstance(address, str) and address.startswith("/avatar/parameters/"):
            params.append({"param": item["name"], "address": address, "type": entry["type"]})
    name = data.get("name")
    return {"name": name if isinstance(name, str) else "Unnamed", "params": params}


# ---------- colour-coded menus ----------
# VRChat silently ignores OSC input to any address containing "#", which colour
# tags like <color=#00AAFF> put there. Its per-avatar file says which address each
# parameter uses, so only the addresses are changed; names and menus are not.
HASH_ADDRESS = re.compile(rb'("address"\s*:\s*")(/avatar/parameters/[^"]*#[^"]*)(")')


def backup_path(path, backup_dir):
    account = os.path.basename(os.path.dirname(os.path.dirname(path)))
    return os.path.join(backup_dir, account, os.path.basename(path))


def _not_redirected(path):
    """False if a link inside the OSC folder leads somewhere else."""
    account = os.path.dirname(os.path.dirname(path))
    expected = os.path.join(os.path.realpath(os.path.dirname(account)), os.path.basename(account),
                            os.path.basename(os.path.dirname(path)), os.path.basename(path))
    return os.path.normcase(os.path.realpath(path)) == os.path.normcase(expected)


def _is_avatar_file(path, raw):
    data = json.loads(raw.decode("utf-8-sig"))  # half-written file: leave it alone
    return (os.path.basename(path).startswith("avtr_") and isinstance(data, dict)
            and str(data.get("id")).startswith("avtr_") and isinstance(data.get("parameters"), list))


def _keep_original(path, raw, backup_dir):
    """Copy it aside without ever writing over an earlier copy."""
    first = keep = backup_path(path, backup_dir)
    number = 0
    while os.path.exists(keep):
        with open(keep, "rb") as handle:
            if handle.read() == raw:
                return
        number += 1
        keep = f"{first}.{number}"
    os.makedirs(os.path.dirname(keep), exist_ok=True)
    shutil.copy2(path, keep)


def unblock(path, backup_dir):
    """Returns True if the file needed fixing. The original is kept in backup_dir."""
    temporary = None
    try:
        with open(path, "rb") as handle:
            raw = handle.read()
        if not (HASH_ADDRESS.search(raw) and _not_redirected(path) and _is_avatar_file(path, raw)):
            return False
        _keep_original(path, raw, backup_dir)
        times = os.stat(path)
        fixed = HASH_ADDRESS.sub(lambda m: m[1] + m[2].replace(b"#", b"") + m[3], raw)
        number, temporary = tempfile.mkstemp(suffix=".tmp", dir=os.path.dirname(path))
        with os.fdopen(number, "wb") as handle:
            handle.write(fixed)
        with open(path, "rb") as handle:
            if handle.read() != raw:  # VRChat rewrote it meanwhile
                return False
        os.replace(temporary, path)
        os.utime(path, ns=(times.st_atime_ns, times.st_mtime_ns))
        return True
    except (OSError, ValueError):
        return False
    finally:
        if temporary and os.path.exists(temporary):
            os.remove(temporary)


# ---------- manners: VRChat's rules for apps that fetch from it ----------
# One request at a time, spaced out, nothing for a while after trouble, and say who is asking.
# https://hello.vrchat.com/creator-guidelines ("API Usage")
USER_AGENT = f"V2OSC/{VERSION} {CONTACT}".strip()


class Later(Exception):
    """Nothing was sent: we're holding back, or closing. Ask again another time."""


class Pacer:
    GAP = 1.0  # seconds between requests
    LONGEST = 6 * 3600

    def __init__(self, clock=time.monotonic):
        self.clock = clock
        self.turn = threading.Lock()
        self.closing = threading.Event()
        self.ready_at = self.quiet_until = 0.0
        self.failures = 0

    def wait(self):
        """Call while holding `turn`, right before a request."""
        if self.clock() < self.quiet_until:
            raise Later
        if self.closing.wait(max(0.0, self.ready_at - self.clock())):
            raise Later
        self.ready_at = self.clock() + self.GAP

    def worked(self):
        self.failures = 0

    def failed(self, code=None, retry_after=None):
        """Go quiet, for twice as long each time it keeps happening."""
        self.failures += 1
        first = 600 if code in (401, 403, 429) else 60  # told to stop, or just a hiccup
        pause = first * 2 ** min(self.failures - 1, 10)
        if retry_after and str(retry_after).isdigit():
            pause = max(pause, int(retry_after))
        self.quiet_until = self.clock() + min(pause, self.LONGEST)


pacer = Pacer()
GONE_FOR = 7 * 24 * 3600  # how long a missing picture is left alone


# ---------- thumbnails ----------
def vrcx_installed():
    """Only looks whether VRCX's folder exists; nothing in it is opened."""
    return os.path.isdir(VRCX_FOLDER)


def find_vrcx():
    """VRCX's database. If you moved it, VRCX's own settings file says where.

    One on a network share is only used if you pick it yourself.
    """
    try:
        with open(os.path.join(VRCX_FOLDER, "VRCX.json"), encoding="utf-8-sig") as handle:
            moved = json.load(handle).get("VRCX_DatabaseLocation")
    except (OSError, ValueError, AttributeError):
        moved = None
    for path in (moved, os.path.join(VRCX_FOLDER, "VRCX.sqlite3")):
        if isinstance(path, str) and not path.startswith(("\\\\", "//")) and os.path.isfile(path):
            return path
    return None


def _from_vrcx(database, query):
    """Rows from VRCX's database (read only), or none if it can't be read."""
    if not database or not os.path.isfile(database):
        return []
    try:
        uri = "file:" + urllib.request.pathname2url(database) + "?mode=ro"
        db = sqlite3.connect(uri, uri=True, timeout=2)
        try:
            return db.execute(query).fetchall()
        finally:
            db.close()
    except sqlite3.Error:
        return []


def is_vrcx_database(path):
    return bool(_from_vrcx(path, "select 1 from sqlite_master where name = 'cache_avatar'"))


def thumbnail_urls(database):
    """avatar_id -> thumbnail URL."""
    return dict(_from_vrcx(database, "select id, thumbnail_image_url from cache_avatar "
                                     "where thumbnail_image_url <> ''"))


def upload_dates(database):
    """avatar_id -> (first uploaded, last updated), as VRCX recorded them."""
    return {avatar_id: (created or "", updated or "") for avatar_id, created, updated
            in _from_vrcx(database, "select id, created_at, updated_at from cache_avatar")}


def thumbnail(avatar_id, url, cache_dir, allowed=lambda: True):
    """Picture as a data: URI, downloaded once from VRChat then kept on disk."""
    path = os.path.join(cache_dir, avatar_id + ".img")
    if not os.path.exists(path):
        if not url or not vrchat_address(url):
            return None
        with pacer.turn:
            if not os.path.exists(path) and not _download(url, path, allowed):
                return None
    with open(path, "rb") as handle:
        data = handle.read()
    kind = "png" if data[:4] == b"\x89PNG" else "jpeg"
    return f"data:image/{kind};base64," + base64.b64encode(data).decode("ascii")


def _download(url, path, allowed):
    """True once the picture is saved. False if VRChat hasn't got it, or you've said no."""
    gone = path[:-4] + ".gone"
    try:
        with open(gone, encoding="utf-8") as handle:
            if handle.read() == url and time.time() - os.path.getmtime(gone) < GONE_FOR:
                return False
    except (OSError, ValueError):
        pass
    pacer.wait()
    if not allowed():
        return False  # you said no while it was queued
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    opener = urllib.request.build_opener(_Redirects(vrchat_address))
    try:
        with opener.open(request, timeout=10) as reply:
            data = reply.read(5_000_000)
    except urllib.error.HTTPError as error:
        if error.code not in (404, 410):
            pacer.failed(error.code, error.headers and error.headers.get("Retry-After"))
            raise
        data = None
    except (OSError, http.client.HTTPException):
        pacer.failed()
        raise
    pacer.worked()
    os.makedirs(os.path.dirname(path), exist_ok=True)
    if data is None:  # deleted avatar: remember, rather than asking every time
        with open(gone, "w", encoding="utf-8") as handle:
            handle.write(url)
        return False
    with open(path + ".tmp", "wb") as handle:
        handle.write(data)
    os.replace(path + ".tmp", path)
    return True
