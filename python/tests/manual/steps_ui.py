import json
worn = core.avatar['id']
other = next(i for i in core.files if i != worn and core.load_avatar(i))
def check(name, value): print(('ok   ' if value else 'FAIL ') + name, flush=True)
def sync(expr): return js(expr)

# Global preset: save, then save again, and keep working from what was saved
click('presets')
before = len(sync("JSON.stringify(editing.presets)"))
button('+ New preset')
js("(()=>{const i=document.querySelector('.pane.right input');i.value='zz check';i.dispatchEvent(new Event('input'))})()")
js("[...document.querySelectorAll('.pane.mid .seg button')].find(b=>b.textContent==='On').click()")
js("document.querySelector('.pane.right .sw').click()"); time.sleep(.5)
button('Save'); time.sleep(1)
check('save reloads the saved copy', sync("!!presetSel && presetSel.name==='zz check' && !!presetSel.shown && !dirty"))
check('button says saved', sync("document.querySelector('#save').textContent.startsWith('Saved')"))
time.sleep(2.2); button('Save'); time.sleep(1)
check('second save keeps it', [p['name'] for p in core.global_presets()].count('zz check') == 1)  # beside your own

# Try with something not saved yet explains itself
js("presetSel.steps.push({param:'Not saved yet', value:true})")
if core.avatar['id'] == sync("editing.id"):
    button('Try'); time.sleep(1)
    check('try explains a skipped step', 'Press Save' in sync("document.querySelector('#savenote').textContent"))
    core.switch(other, fresh=True); time.sleep(1.5)
    check('try greys out after you switch avatar', sync("[...document.querySelectorAll('.needs-worn')].every(b=>b.disabled)"))
    core.switch(worn, fresh=True); time.sleep(1.5)
    check('and comes back', sync("[...document.querySelectorAll('.needs-worn')].every(b=>!b.disabled)"))
js("dirty=false")

# Picking another avatar while it loads slowly
click('edit')
js("window.real=api.editor; window.slow=id=>new Promise(r=>setTimeout(r,2000)).then(()=>real(id)); api={...api, editor:slow}")
js(f"openEditor('{other}','edit')"); time.sleep(.5)
check('old avatar locked while loading', sync("document.querySelector('#page').inert"))
time.sleep(3)
check('unlocked on the new one', sync(f"editing.id==='{other}' && !document.querySelector('#page').inert"))
js(f"openEditor('{worn}','edit')"); time.sleep(.3); js("document.querySelector('[data-p=themes]').click()"); time.sleep(3.5)
check('a late load does not drag you back', sync("page==='themes' && !document.querySelector('#page').inert"))
js("api={...api, editor:real}")

# Avatar cards follow the worn avatar, without losing the search text
click('lib')
js("(()=>{const i=document.querySelector('#page input.wide');i.value='a';i.dispatchEvent(new Event('input'))})()"); time.sleep(.5)
core.switch(other, fresh=True); time.sleep(1.5)
check('card follows the avatar', sync(f"[...document.querySelectorAll('.av.cur')].every(c=>c.dataset.id==='{other}')"))
check('search text kept', sync("document.querySelector('#page input.wide').value==='a'"))
core.switch(worn, fresh=True); time.sleep(1.5)

# Redraws keep a selection and keyboard focus
click('now')
js("(()=>{const i=document.querySelector('#search');i.focus();i.value='a';i.dispatchEvent(new Event('input'))})()"); time.sleep(.8)
js("(()=>{const i=document.querySelector('#search');i.value='to';i.dispatchEvent(new Event('input'))})()"); time.sleep(.8)
js("(()=>{const i=document.querySelector('#search');i.focus();i.setSelectionRange(0,2)})()"); core.heard = 'one'; time.sleep(1.5)
check('selection kept', sync("document.activeElement.id==='search' && document.activeElement.selectionEnd-document.activeElement.selectionStart===2"))
js("(()=>{const i=document.querySelector('#search');i.value='';i.dispatchEvent(new Event('input'))})()"); time.sleep(.8)
for kind in ('slide:', 'row:'):
    found = js(f"(()=>{{const e=[...document.querySelectorAll('#page [id^=\"{kind}\"]')].find(e=>e.offsetParent); if(!e) return ''; e.focus(); return e.id}})()")
    core.heard = kind; time.sleep(1.5)
    check(kind + ' keeps focus', not found or sync("document.activeElement.id") == found)

# Deleting something you added asks first
click('edit')
button('+ Add control')
js("(()=>{const i=document.querySelector('.pane.right input');i.value='temp';i.dispatchEvent(new Event('input'))})()")
js("window.asked=''; window.confirm=q=>{asked=q;return false}"); button('Remove')
check('asks before deleting, and keeps it on no', sync("asked.includes(\"can't be restored\") && editing.controls.some(c=>c.name==='temp')"))
js("window.confirm=()=>true; dirty=false")
click('presets'); shot('v201_presets'); click('edit'); shot('v201_edit')
