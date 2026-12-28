js(r"""
window.alerts=0; window.said={}; window.alert=m=>{alerts++; said[m]=(said[m]||0)+1};
window.done=0; window.pagesSeen={};
let seed=99; const rand=n=>{seed=(seed*16807)%2147483647;return seed%n};
(async()=>{
  const sleep=ms=>new Promise(r=>setTimeout(r,ms));
  for(let step=0;step<2100;step++){
    if(step%150===0){const order=['game','chat','edit','presets','auto','now','chat','voice','presets','themes','game','auto','log','chat'];document.querySelector('[data-p='+order[(step/150)%order.length]+']').click();await sleep(2500);}
    if(page==='edit' && step%30===0 && !document.querySelector('#picker')){
      let t=document.querySelector('#target');
      if(!t){[...document.querySelectorAll('#page button')].find(b=>b.textContent==='+ Add control')?.click();t=document.querySelector('#target');}
      t?.click();
    }
    const dlg=document.querySelector('#guide'); if(dlg.open && rand(3)===0) dlg.close();
    pagesSeen[page]=1;
    const picker=document.querySelector('#picker');
    if(picker) window.picks=(window.picks||0)+1;
    const list=[...document.querySelectorAll(picker?'#picker button,#picker input':'#page button,#page input,#page select,#page summary,#page .item,#pause,#help')].filter(e=>!e.disabled && e.offsetParent!==null);
    if(!list.length){await sleep(50);continue}
    const e=list[rand(list.length)];
    try{
      if(e.tagName==='SELECT'){e.dispatchEvent(new FocusEvent('focus'));if(e.options.length){e.value=e.options[rand(e.options.length)].value;e.dispatchEvent(new Event('change'))}}
      else if(e.tagName==='INPUT'){e.focus();e.value=e.type==='number'||e.type==='range'?String(rand(101)):['','a','dress','x, y','<b>hi</b>','   '][rand(6)];e.dispatchEvent(new Event('input'));if(rand(2))e.dispatchEvent(new Event('change'))}
      else e.click();
    }catch(x){errs.push('step '+step+' '+x)}
    done++; await sleep(12);
  }
  window.finished=true;
})();
""")
for _ in range(95):
    time.sleep(1)
    for p in (core.avatar or {}).get('params', [])[::17]:
        if p['type'] == 'Bool': core.on_message(p['address'], not core.values.get(p['address'], False))
    if js('!!window.finished'): break
print('actions', js('done'), 'pages', js('Object.keys(pagesSeen).join()'), 'alerts', js('alerts'), 'finished', js('!!window.finished'))
print('nodes', js("document.querySelectorAll('*').length"), 'activity errors', [l['result'] for l in core.log if 'fail' in l['result'].lower() or "couldn't" in l['result'].lower()][:5])
print('popups', js('JSON.stringify(window.said)'), 'steps inside the control picker', js('window.picks||0'))
