"""Opens the real app on a copy of your data; nothing is sent to VRChat. Optional arg: output folder."""
import sys, time, subprocess, os, shutil, tempfile
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT); sys.dont_write_bytecode = True
import webview, app, core as C
HERE = os.path.dirname(os.path.abspath(__file__))
S = sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp(); D = S + r'\datacopy'; shutil.rmtree(D, True); os.path.isdir(ROOT + r'\data') and shutil.copytree(ROOT + r'\data', D)
class Quiet:
    sent = []
    def send(self, *a): self.sent.append(a)
core = C.Core(D, Quiet()); core.repair_all = lambda: None; core.settings['skip_welcome'] = True; core.start(); core.status['mic'] = 'ok'
W = int(sys.argv[2]) if len(sys.argv) > 2 else 1060
# On the second monitor if there is one: leave the main one free.
aside = next((m for m in webview.screens if m.x or m.y), None)
where = {'x': aside.x + 180, 'y': aside.y + 650} if aside else {}
w = webview.create_window('V2OSC check', os.path.join(ROOT, 'ui', 'index.html'), js_api=app.Api(core), width=W, height=740, background_color='#111113', **where)
SHOT = open(HERE + r'\shot.ps1').read().replace("'V2OSC smoke'", "'V2OSC check'")
def shot(n): subprocess.run(['powershell', '-NoProfile', '-Command', SHOT], env={**os.environ, 'OUT': S + '\\' + n + '.png'})
js = w.evaluate_js
def click(p): js(f"document.querySelector('[data-p={p}]').click()"); time.sleep(2.5)
def button(text): js(f"[...document.querySelectorAll('button')].find(b=>b.textContent==={text!r}).click()"); time.sleep(.8)
def run():
    try:
        time.sleep(7)
        js("window.errs=[];window.onerror=(m,s,l)=>errs.push(m+' '+l);console.error=m=>errs.push(String(m));window.alert=m=>errs.push('alert '+m);window.confirm=()=>true;window.addEventListener('unhandledrejection',e=>errs.push(String(e.reason)))")
        exec(open(HERE + r'\steps_ui.py').read(), globals())
        print('errors', js('window.errs'))
    finally:
        w.destroy()
webview.start(run)
