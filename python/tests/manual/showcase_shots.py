"""Retakes showcase/shots with a made-up avatar. Nothing from this PC appears in them."""
import base64, json, os, subprocess, sys, tempfile, time
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT); sys.dont_write_bytecode = True
import webview, app, core as C, vrchat, voice

OUT = os.path.join(ROOT, "showcase", "shots")
TEMP = tempfile.mkdtemp()

def svg(back, head, extra):
    text = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 90"><rect width="120" height="90" fill="{back}"/>'
            f'{extra}{head}<circle cx="48" cy="48" r="5" fill="#222"/><circle cx="72" cy="48" r="5" fill="#222"/></svg>')
    return "data:image/svg+xml;base64," + base64.b64encode(text.encode()).decode()

AVATARS = {
    "Fox": svg("#3d6b8f", '<circle cx="60" cy="52" r="28" fill="#f08a3c"/>',
               '<path d="M32 40 38 8 58 28Z M88 40 82 8 62 28Z" fill="#f08a3c"/>'),
    "Robot": svg("#5b4b8a", '<rect x="32" y="26" width="56" height="50" rx="10" fill="#cfd6dd"/>',
                 '<path d="M60 26V12" stroke="#cfd6dd" stroke-width="4"/><circle cx="60" cy="11" r="6" fill="#ff6b6b"/>'),
    "Cat": svg("#3f7d5c", '<circle cx="60" cy="52" r="28" fill="#e9e4da"/>',
               '<path d="M33 44 34 14 56 28Z M87 44 86 14 64 28Z" fill="#e9e4da"/>'),
}
TOGGLES = [("Clothes", ["Jacket", "Hoodie", "Jeans", "Sneakers"]),
           ("Accessories", ["Glasses", "Headphones", "Hat", "Scarf"]),
           ("Extras", ["Cat Ears", "Tail", "Wings"])]
params = [(f"Toggle/{menu} Menu/{name}", "Bool") for menu, names in TOGGLES for name in names]
params.append(("Radial/Extras Menu/Tail Wag", "Float"))
ids, pictures = {}, {}
for number, (name, picture) in enumerate(AVATARS.items(), 1):
    avatar_id = f"avtr_00000000-0000-0000-0000-00000000000{number}"
    path = os.path.join(TEMP, avatar_id + ".json")
    with open(path, "w") as handle:
        json.dump({"id": avatar_id, "name": name, "parameters": [
            {"name": p, "input": {"address": "/avatar/parameters/" + p.replace(" ", "_"), "type": t}}
            for p, t in params]}, handle)
    ids[avatar_id], pictures[avatar_id] = path, picture

# Nothing real: no avatars, pictures or microphones from this PC, and the game is never asked.
vrchat.avatar_files = lambda: dict(ids)
vrchat.all_avatar_files = lambda: []
vrchat.thumbnail_urls = lambda database: {}
vrchat.upload_dates = lambda database: {}
voice.microphones = lambda: ["Microphone"]
voice.default_microphone = lambda: "Microphone"

class Quiet:
    def send(self, *a): pass

core = C.Core(os.path.join(TEMP, "data"), Quiet())
core.settings.update(skip_welcome=True, wake="computer", theme="midnight", mode="each", listening=True)
first = next(iter(ids))
for number, name in enumerate(AVATARS, 1):
    core.set_voice_name(f"avtr_00000000-0000-0000-0000-00000000000{number}", name.lower())
core.switch(first, fresh=True)
rows = core.build_controls(core.load_avatar(first))
step = {c["name"]: c["param"] for c in rows}
preset = lambda name, **on: {"name": name, "also": [], "steps": [{"param": step[k.replace("_", " ")], "value": v} for k, v in on.items()]}
next(c for c in rows if c["name"] == "Glasses")["also"] = ["specs"]
core.save_setup(first, rows, [preset("cozy", Hoodie=True, Jacket=False, Headphones=True, Scarf=True),
                              preset("going out", Jacket=True, Hat=True, Glasses=True)])
for c in core.controls:
    core.values[c["address"]] = 0.6 if c["type"] == "Float" else c["name"] in ("Hoodie", "Jeans", "Sneakers", "Glasses", "Cat Ears", "Tail")
core.status.update(game=True, mic="ok", port="", warn=[])
core.heard = "computer glasses on"

class Api(app.Api):
    def picture(self, avatar_id):
        return pictures.get(avatar_id)

window = webview.create_window("V2OSC demo", os.path.join(ROOT, "ui", "index.html"), js_api=Api(core),
                               width=1060, height=740, background_color="#111113")
CROP = r'''
Add-Type -AssemblyName System.Drawing
Add-Type 'using System;using System.Runtime.InteropServices;public class W{[DllImport("user32.dll")]public static extern IntPtr FindWindow(string c,string t);[DllImport("user32.dll")]public static extern bool PrintWindow(IntPtr h,IntPtr d,uint f);[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);[DllImport("user32.dll")]public static extern bool GetClientRect(IntPtr h,out R r);[DllImport("user32.dll")]public static extern bool ClientToScreen(IntPtr h,ref P p);[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();public struct R{public int L,T,Rr,B;}public struct P{public int X,Y;}}'
[W]::SetProcessDPIAware()|Out-Null
$h=[W]::FindWindow([NullString]::Value,'V2OSC demo')
$r=New-Object W+R;[W]::GetWindowRect($h,[ref]$r)|Out-Null
$c=New-Object W+R;[W]::GetClientRect($h,[ref]$c)|Out-Null
$p=New-Object W+P;[W]::ClientToScreen($h,[ref]$p)|Out-Null
$b=New-Object System.Drawing.Bitmap(($r.Rr-$r.L),($r.B-$r.T));$g=[System.Drawing.Graphics]::FromImage($b);$d=$g.GetHdc()
[W]::PrintWindow($h,$d,2)|Out-Null;$g.ReleaseHdc($d)
$area=New-Object System.Drawing.Rectangle(($p.X-$r.L),($p.Y-$r.T),$c.Rr,$c.B)
$b.Clone($area,$b.PixelFormat).Save($env:OUT)
'''
js = window.evaluate_js
def shot(name):
    subprocess.run(["powershell", "-NoProfile", "-Command", CROP], env={**os.environ, "OUT": os.path.join(OUT, name + ".png")}, check=True)
def page(name):
    js(f"document.querySelector('[data-p={name}]').click()"); time.sleep(3)

def run():
    try:
        time.sleep(6)
        js("window.errs=[];window.onerror=(m,s,l)=>errs.push(m+' '+l)")
        shot("toggles")
        page("presets"); shot("presets")
        page("lib"); shot("avatars")
        page("edit")
        js("[...document.querySelectorAll('.pane.left .cat')].find(b=>b.textContent.startsWith('Accessories')).click()"); time.sleep(1)
        shot("edit")
        page("voice"); shot("voice")
        print("errors", js("window.errs"))
    finally:
        window.destroy()
webview.start(run)
