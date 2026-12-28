"use strict";

/* ---------- choosing what a toggle changes ---------- */
// Folders on the left, what's in them on the right, or flip it in VRChat and it's picked up.
// adding: several things to change along with it, all of its type so they take the same value.
function pickControl(current, control, choose, adding = false) {
  const taken = new Map((adding ? [] : current.controls).filter(o => o !== control && o.param).map(o => [o.param, o]));
  const own = new Set(adding ? [control.param, ...(control.extra || []),
    ...(control.more || []).filter(m => (control.extra || []).includes(m.saved)).map(m => m.param)] : []);
  const free = current.params.filter(p => !taken.has(p.param) && (!adding || p.type === control.type && !own.has(p.param)));
  const offered = new Set(free);
  const folderOf = p => p.label.split(" › ").slice(0, -1).join(" › ") || "Other";
  const nameOf = p => p.label.split(" › ").pop();
  // Adding to a toggle, you know your other toggles by the names you gave them.
  const toggles = new Map(!adding ? [] : current.controls.filter(o => o.param && o.name && !o.removed).map(o => [o.param, o.name]));
  const display = (p, full) => toggles.get(p.param) || (full ? p.label : nameOf(p));
  const folders = [...new Set(free.map(folderOf))].sort((a, b) => (a === "Other") - (b === "Other") || a.localeCompare(b));
  let picked = new Set(free.filter(p => !adding && p.param === control.param));
  // Adding starts beside the toggle itself, or else among your other toggles.
  const main = current.params.find(p => p.param === control.param);
  const near = adding && [main && folderOf(main), ...free.filter(p => toggles.has(p.param)).map(folderOf)]
    .find(f => folders.includes(f));
  let folder = picked.size ? folderOf([...picked][0]) : near || folders[0];
  let looking = false, starting = false, round = 0, seen = "";
  const ticked = new Set();  // what flipping has ticked already, so unticking sticks
  let found = [];  // what has changed in game since you asked

  const search = el("input", {placeholder: "Search, e.g. mirror", ariaLabel: "Search"});
  const game = el("button", {textContent: "◉ Pick it in game", title: "Flip the toggle in VRChat and it's picked up here"});
  const note = el("div", {className: "picknote"});
  note.setAttribute("role", "status");
  const left = el("div"), right = el("div");
  const chosen = el("div", {className: "muted"});
  const use = el("button", {className: "main", textContent: "Use this"});
  const box = el("dialog", {id: "picker", className: adding ? "multi" : ""},
    el("h1", {textContent: adding ? `Add to “${control.name.trim() || "this toggle"}”` : "Choose what it controls"}),
    adding ? muted(`Only ${control.type} entries are listed, so they can all take the same value.`) : null,
    el("div", {className: "picktop"}, search, game),
    note,
    el("div", {className: "pickcols"}, left, right),
    el("div", {className: "pickfoot"}, chosen,
      el("button", {textContent: "Cancel", onclick: () => box.close()}), use));

  const words = () => search.value.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = p => words().every(w => `${p.label} ${p.param} ${toggles.get(p.param) || ""}`.toLowerCase().includes(w));
  const listed = () => looking && found.length ? found
    : words().length ? free.filter(matches)
    : free.filter(p => folderOf(p) === folder);

  const footer = () => {
    const names = [...picked].map(p => display(p, true));
    chosen.replaceChildren(...names.length
      ? [names.length > 1 ? `Picked ${names.length}: ` : "Picked: ", el("b", {textContent: names.join(", ")})]
      : ["Nothing picked yet"]);
    use.textContent = !adding ? "Use this" : names.length > 1 ? `Add ${names.length}` : "Add";
    use.disabled = !names.length;
  };
  const accept = () => {
    if (!picked.size) return;
    const list = [...picked];
    box.close();
    choose(adding ? list : list[0]);
  };
  const mark = () => {
    right.querySelectorAll(".prow").forEach(b => {
      b.classList.toggle("sel", picked.has(b.item));
      b.setAttribute("aria-pressed", picked.has(b.item));
    });
    footer();
  };
  const choice = p => {
    if (!adding) picked = new Set([p]);
    else if (!picked.delete(p)) picked.add(p);
    stop();  // you've chosen, so the list mustn't change under you
    mark();
  };
  const row = (p, full) => {
    const button = el("button", {className: "prow", item: p, onclick: () => choice(p),
      ondblclick: adding ? null : accept},
      el("span", {className: "name", textContent: display(p, full), title: p.label}), reading(p));
    return button;
  };
  const render = () => {
    const searching = words().length > 0;
    const live = looking && found.length > 0;
    left.replaceChildren(...folders.map(f => {
      const count = free.filter(p => folderOf(p) === f && matches(p)).length;
      if (!count) return null;
      return el("button", {className: "cat" + (!searching && !live && f === folder ? " on" : ""),
        onclick: () => { stop(); search.value = ""; folder = f; right.scrollTop = 0; render(); }},
        el("span", {textContent: f}), muted(count));
    }).filter(Boolean));
    const list = listed();
    right.replaceChildren(...list.map(p => row(p, searching || live)));
    if (!list.length) right.append(el("p", {className: "muted", textContent: free.length ? "Nothing matches."
      : adding ? "There's nothing else of this type on this avatar." : "Everything on this avatar is already a toggle."}));
    mark();
    paintReadings();
  };

  const stop = () => {
    const was = looking || starting;
    looking = starting = false;
    round++;
    if (!was) return;
    api.pick_stop();
    game.textContent = "◉ Pick it in game";
    game.classList.remove("on");
    note.textContent = "";
    if (picked.size) folder = folderOf([...picked][0]);
  };
  // Why something you flipped isn't on offer.
  const why = p => {
    if (adding) return own.has(p.param) ? `“${p.label}” is already on this toggle. Flip a different one.`
      : `“${p.label}” is a ${p.type} and this toggle is a ${control.type}, so they can't share a value. A preset can do both.`;
    const have = taken.get(p.param);
    return `That one is already in your toggles as “${have.name || p.label}”`
      + (have.removed ? ", under Removed." : ".") + " Flip a different one.";
  };
  // VRChat changed something since we started looking.
  const update = addresses => {
    const byAddress = new Map(current.params.map(p => [p.address, p]));
    const all = addresses.map(a => byAddress.get(a)).filter(Boolean);
    const key = all.map(p => p.param).join("\n");
    if (key === seen) return;
    seen = key;
    found = all.filter(p => offered.has(p));
    if (adding) {
      found.filter(p => !ticked.has(p)).forEach(p => { ticked.add(p); picked.add(p); });
      if (found.length) note.textContent = `Ticked what you flipped (${found.length}). Flip more, click to untick, or press Add.`;
    } else if (found.length) {
      picked = new Set(found.length === 1 ? found : []);
      note.textContent = found.length === 1 ? `Got it: ${found[0].label}`
        : `${found.length} things changed. Click the one you meant.`;
    }
    if (!found.length && all.length) note.textContent = why(all[0]);
    render();
  };
  const watch = async mine => {
    while (looking && mine === round) {
      const addresses = await api.pick_read(current.id);
      if (mine !== round) return;
      if (addresses === null) {
        stop();
        note.textContent = "The avatar changed or reloaded. Press “Pick it in game” again.";
        render();
        return;
      }
      update(addresses);
      await new Promise(done => setTimeout(done, 300));
    }
  };
  game.onclick = async () => {
    if (looking || starting) { stop(); render(); return; }
    const mine = ++round;
    starting = true;
    const problem = await api.pick_start(current.id, current.params.map(p => p.address));
    if (mine !== round) {  // closed or typed meanwhile
      if (!starting && !looking) api.pick_stop();
      return;
    }
    starting = false;
    if (problem) { note.textContent = problem; return; }
    looking = true;
    found = [];
    seen = "";
    ticked.clear();
    search.value = "";
    game.textContent = "Stop looking";
    game.classList.add("on");
    note.textContent = (adding ? "Waiting… now flip what you want to add in your VRChat menu."
      : "Waiting… now flip the toggle in your VRChat menu.")
      + (S.status.game ? "" : " (VRChat doesn't seem to be connected.)");
    render();
    watch(mine);
  };
  search.oninput = () => { stop(); right.scrollTop = 0; render(); };
  search.onkeydown = e => {
    if (e.key !== "Enter") return;
    const list = listed();
    if (words().length && list.length === 1) { picked.add(list[0]); if (!adding) picked = new Set(list); accept(); }
  };
  use.onclick = accept;
  box.onclose = () => {
    stop();
    box.remove();
  };

  document.body.append(box);
  box.showModal();
  render();
  search.focus();
}
