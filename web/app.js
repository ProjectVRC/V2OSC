"use strict";
const $ = s => document.querySelector(s);
let api, S, page = "now", drawn = "", editing = null, dirty = false, avatarList = [];
let dragging = false, opening = 0, revision = 0, editError = "", search = "";
let readings = null;        // live values, when you're wearing the avatar being edited
let editCat = "", editSel = null, presetSel = null;  // what the split views are showing
let saving = false;
let widths = null;          // the column widths you've dragged to, by name
const pics = {};
const openGroups = {};      // remembers which menus you opened, across redraws

const PAGES = [
  ["now", "Now wearing", '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="2.5"/>'],
  ["lib", "Avatars", '<circle cx="12" cy="8" r="4"/><path d="M4 20c1-4 4.5-6 8-6s7 2 8 6"/>'],
  ["edit", "Edit toggles", '<path d="M4 20l1-4L16 5l3 3L8 19z"/>'],
  ["presets", "Presets", '<path d="M12 4l2.4 5 5.6.8-4 3.9 1 5.5-5-2.7-5 2.7 1-5.5-4-3.9 5.6-.8z"/>'],
  ["game", "VRChat", '<rect x="3" y="7" width="18" height="12" rx="3"/><circle cx="12" cy="13" r="3.5"/><path d="M8 7l1.5-3h5L16 7"/>'],
  ["chat", "Chatbox", '<path d="M4 5h16v11H10l-5 4v-4H4z"/>'],
  ["auto", "Automatic", '<path d="M13 3L5 14h6l-1 7 8-11h-6z"/>'],
  ["voice", "Audio", '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0014 0M12 18v3"/>'],
  ["themes", "Themes", '<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 010 16z" fill="currentColor"/>'],
  ["log", "Activity", '<path d="M5 7h14M5 12h14M5 17h9"/>'],
  ["perms", "Permissions", '<path d="M12 3l8 3v5c0 5-3.500 8.500-8 10-4.500-1.500-8-5-8-10V6z"/>'],
];
const THEMES = [["midnight", "Midnight", "The original"], ["black", "Black", "For OLED screens"],
  ["slate", "Slate", "Blue grey"], ["grape", "Grape", "Purple"], ["rose", "Rose", "Pink"],
  ["forest", "Forest", "Green"], ["light", "Light", "Bright"]];
const SIZES = [["", "Default"], ["medium", "Medium"], ["large", "Large"]];

// Avatar page orders. Dates are ISO text, so they compare as text; unknown ones go last.
// The last item is the permission an order gets its data from.
const SORTS = [
  ["", "Named first", null],
  ["new", "Newest upload", (a, b) => b.uploaded.localeCompare(a.uploaded), "use_vrcx"],
  ["old", "Oldest upload", (a, b) => (a.uploaded || "9999").localeCompare(b.uploaded || "9999"), "use_vrcx"],
  ["updated", "Last updated", (a, b) => b.updated.localeCompare(a.updated), "use_vrcx"],
  ["worn", "Last worn", (a, b) => b.lastWorn.localeCompare(a.lastWorn), "use_vrcxd"],
  ["author", "Author", (a, b) => !a.author - !b.author || a.author.localeCompare(b.author), "use_vrcxd"],
  ["name", "Name", (a, b) => a.name.localeCompare(b.name)],
];
const day = iso => iso ? new Date(iso).toLocaleDateString(undefined, {day: "numeric", month: "short", year: "numeric"}) : "unknown";

/* ---------- small pieces ---------- */
// Builds elements with textContent only, so names from avatar files can't inject HTML.
function el(tag, props = {}, ...kids) {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids.filter(k => k !== null && k !== undefined && k !== false));
  return e;
}
const muted = text => el("span", {className: "muted", textContent: text});
const field = text => el("label", {className: "field", textContent: text});
const changed = () => {
  dirty = true;
  revision++;
  const save = $("#save");
  if (save) save.disabled = false;
};

function options(list, current) {
  return list.map(([value, text]) => el("option", {value, textContent: text, selected: value === current}));
}
function thumb(id) {
  const img = el("img", {className: "thumb", alt: ""});
  if (pics[id]) img.src = pics[id];
  else if (id) api.picture(id).then(u => { if (u) { pics[id] = u; img.src = u; } });
  return img;
}
function switcher(on, onchange, title = "") {
  const button = el("button", {className: "sw" + (on ? " on" : ""), title});
  button.setAttribute("role", "switch");
  button.setAttribute("aria-checked", on);
  button.onclick = () => {
    on = !on;
    button.classList.toggle("on", on);
    button.setAttribute("aria-checked", on);
    onchange(on);
  };
  return button;
}
function pageHead(picture, title, subtitle, ...actions) {
  return el("div", {className: "head"}, picture,
    el("div", {className: "title"}, typeof title === "string" ? el("h1", {textContent: title}) : title,
      subtitle ? el("div", {className: "muted", textContent: subtitle}) : null),
    el("div", {className: "actions"}, ...actions));
}
const empty = (title, text) => el("div", {className: "empty"}, el("h1", {textContent: title}),
  el("p", {className: "muted", textContent: text || ""}));

// One collapsible card per parent menu.
function groups(scope, controls, body, {openIf, note, remember = true} = {}) {
  const byMenu = new Map();
  controls.forEach(c => { if (!byMenu.has(c.menu)) byMenu.set(c.menu, []); byMenu.get(c.menu).push(c); });
  return [...byMenu].map(([menu, list]) => {
    const key = scope + "/" + menu;
    const byDefault = controls.length <= 30 || list.some(c => c.main) || (openIf && openIf(list));
    const open = !remember || (key in openGroups ? openGroups[key] : byDefault);
    const summary = el("summary", {}, el("span", {textContent: menu}), note ? note(list) : null,
      el("span", {className: "count", textContent: list.length}));
    const details = el("details", {open, className: "card group"}, summary, ...body(list, menu));
    if (remember) details.ontoggle = () => { openGroups[key] = details.open; };
    return details;
  });
}
const foldButtons = () => {
  const set = open => document.querySelectorAll("#page details.group").forEach(d => { d.open = open; });
  return el("div", {className: "tools"},
    el("button", {textContent: "Collapse all", onclick: () => set(false)}),
    el("button", {textContent: "Expand all", onclick: () => set(true)}));
};

// Plain text on purpose: scrolling past can't change anything.
function paintReadings() {
  document.querySelectorAll(".reading").forEach(span => {
    const c = span.control;
    const raw = readings && c.param ? readings[c.address] : undefined;
    let text = "–";
    if (raw !== undefined && raw !== null) {
      if (c.type === "Float") text = Math.round(raw * 100) + "%";
      else if (c.type === "Int") text = String(Number(raw));
      else text = (c.inverted ? !raw : !!raw) ? "On" : "Off";
    }
    span.title = !readings ? "Wear this avatar to see its value" : "Current value";
    span.replaceChildren(...[c.param ? el("small", {textContent: c.type}) : null,
      el("b", {textContent: text})].filter(Boolean));
  });
}
const reading = c => Object.assign(el("span", {className: "reading"}), {control: c});

/* ---------- draggable dividers ---------- */
// name -> [narrowest, widest]. A width you haven't dragged comes from style.css.
const LIMITS = {nav: [150, 360], editLeft: [130, 420], editRight: [200, 460],
  presetLeft: [150, 460], presetRight: [200, 460]};
const setWidth = (name, px) => px
  ? document.documentElement.style.setProperty("--w-" + name, px + "px")
  : document.documentElement.style.removeProperty("--w-" + name);

// The line between two columns. side is 1 when its column is to the left, -1 to the right.
function grip(name, column, side = 1) {
  const line = el("div", {className: "grip " + name, tabIndex: 0, title: "Drag to resize · double-click to reset"});
  line.setAttribute("role", "separator");
  line.setAttribute("aria-orientation", "vertical");
  const resize = px => {
    const [least, most] = LIMITS[name];
    widths[name] = Math.round(Math.min(most, Math.max(least, px)));
    setWidth(name, widths[name]);
  };
  const keep = () => api.set_setting("widths", widths);
  line.onpointerdown = down => {
    if (down.button) return;
    down.preventDefault();
    try { line.setPointerCapture(down.pointerId); } catch {}
    const zoom = parseFloat(getComputedStyle(document.body).zoom) || 1;
    const from = column.offsetWidth;  // what you see, even if the window has squeezed it
    line.classList.add("on");
    line.onpointermove = move => resize(from + side * (move.clientX - down.clientX) / zoom);
    line.onpointerup = line.onlostpointercapture = () => {
      if (!line.onpointermove) return;
      line.onpointermove = null;
      line.classList.remove("on");
      keep();
    };
  };
  line.ondblclick = () => { delete widths[name]; setWidth(name); keep(); };
  line.onkeydown = e => {
    const step = {ArrowLeft: -16, ArrowRight: 16}[e.key];
    if (!step) return;
    e.preventDefault();
    resize(column.offsetWidth + side * step);
    keep();
  };
  return line;
}

/* ---------- dragging rows into a new order ---------- */
// Puts the dragged things into the places they held between them. False if nothing moved.
function rearrange(all, wanted) {
  const places = wanted.map(item => all.indexOf(item)).sort((a, b) => a - b);
  if (wanted.every((item, i) => all[places[i]] === item)) return false;
  places.forEach((at, i) => { all[at] = wanted[i]; });
  return true;
}

// Sortable rows with the same parent trade places. done() gets their .item values, top to bottom.
function sortable(row, item, done) {
  row.classList.add("sortable");
  row.item = item;
  row.addEventListener("pointerdown", down => {
    const inner = down.target.closest("button, input");
    if (down.button || (inner && inner !== row)) return;
    const pane = row.closest(".pane"), parent = row.parentElement;
    const rows = () => [...parent.children].filter(e => e.classList.contains("sortable"));
    let moving = false, y = down.clientY, timer = null;
    const place = () => {
      const others = rows().filter(e => e !== row);
      const next = others.find(e => { const box = e.getBoundingClientRect(); return y < box.top + box.height / 2; });
      if (next) { if (row.nextElementSibling !== next) next.before(row); }
      else if (others.length && others.at(-1).nextElementSibling !== row) others.at(-1).after(row);
    };
    const scroll = () => {  // holding near the top or bottom of the list scrolls it
      const box = pane.getBoundingClientRect();
      const by = y < box.top + 36 ? -9 : y > box.bottom - 36 ? 9 : 0;
      if (by) { pane.scrollTop += by; place(); }
    };
    const move = event => {
      if (event.pointerId !== down.pointerId) return;
      if (!(event.buttons & 1)) return finish(false);  // let go somewhere we didn't hear about
      y = event.clientY;
      if (!moving) {
        if (Math.abs(y - down.clientY) < 6) return;
        moving = true;
        row.classList.add("moving");
        document.body.classList.add("sorting");
        timer = setInterval(scroll, 30);
      }
      place();
    };
    const up = event => { if (event.pointerId === down.pointerId) finish(event.type === "pointerup"); };
    const lost = () => finish(false);
    const finish = dropped => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      window.removeEventListener("blur", lost);
      clearInterval(timer);
      if (!moving) return;  // an ordinary click
      row.classList.remove("moving");
      document.body.classList.remove("sorting");
      if (dropped) {  // letting go mustn't also count as a click on whatever is underneath
        const swallow = click => { click.stopPropagation(); click.preventDefault(); };
        window.addEventListener("click", swallow, true);
        setTimeout(() => window.removeEventListener("click", swallow, true));
      }
      if (!row.isConnected) return;  // the page was redrawn mid-drag
      if (dropped) done(rows().map(e => e.item));
      else draw();  // back to how it was
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
    window.addEventListener("blur", lost);
  });
}

/* ---------- now wearing ---------- */
function now() {
  const a = S.avatar;
  if (!a) return [empty("No avatar yet", "Start VRChat with OSC on, then switch avatars once.")];
  const wake = S.settings.wake;
  const wanted = search.trim().toLowerCase();
  const shown = S.controls.filter(c => !wanted || `${c.name} ${c.menu}`.toLowerCase().includes(wanted));
  const out = [
    pageHead(thumb(a.id), a.name, `${S.controls.length} controls · say “${wake}, …”`,
      el("input", {id: "search", className: "search", placeholder: "Search toggles", value: search,
        oninput: e => { search = e.target.value; draw(); }})),
    el("div", {className: "card heard",
      textContent: S.heard ? `Heard: “${S.heard}”` : `Try: “${wake}, …” then a name and “on” or “off”`})];
  const warn = text => out.push(el("div", {className: "warn", textContent: text}));
  const few = list => list.slice(0, 6).join(", ") + (list.length > 6 ? ` and ${list.length - 6} more` : "");
  if (S.notice) warn(S.notice);
  if (S.status.warn.length) warn(`The recognizer doesn't know: ${few(S.status.warn)}. Rename those if you want to say them.`);
  if (S.clashes.length) warn(`Shared names, so say the menu first (e.g. “top dress”): ${few(S.clashes)}`);
  if (!a.loaded) out.push(el("p", {textContent: "VRChat hasn't written a file for this avatar yet. Check OSC is on, then switch to another avatar and back."}));
  else if (!S.controls.length) out.push(el("p", {}, "This avatar has no menu names in its file. ",
    el("button", {textContent: "Add controls", onclick: () => openEditor(a.id, "edit")})));
  if (S.presets.length) out.push(el("div", {className: "chips"}, ...S.presets.map(p =>
    el("button", {textContent: "★ " + p.name, title: `Say “${wake}, ${p.name}”`,
      onclick: () => api.apply_preset(a.id, p.name, p.steps).then(refresh)}))));
  const toggleRow = c => {
    if (c.type === "Float") {
      const percent = muted(Math.round((c.value || 0) * 100) + "%");
      // While the slider is held, the page isn't redrawn underneath it.
      return el("div", {className: "trow"}, el("span", {textContent: c.name}),
        el("input", {type: "range", min: 0, max: 100, value: Math.round((c.value || 0) * 100),
          id: "slide:" + c.param,
          onpointerdown: () => { dragging = true; },
          oninput: e => { percent.textContent = e.target.value + "%"; },
          onchange: e => { dragging = false; api.press(a.id, c.param, e.target.value / 100).then(refresh); }}),
        percent);
    }
    const known = c.value !== null && c.value !== undefined;
    return el("button", {className: "trow " + (!known ? "unknown" : c.value ? "on" : ""), id: "row:" + c.param,
      onclick: () => api.press(a.id, c.param, !c.value).then(refresh)},
      el("span", {textContent: c.name}), el("span", {className: "sw"}));
  };
  if (shown.length) {
    out.push(foldButtons(), el("div", {className: "columns"},
      ...groups("now:" + a.id, shown, list => list.map(toggleRow), {remember: !wanted})));
  } else if (wanted) out.push(el("p", {className: "muted", textContent: "No toggle matches that."}));
  return out;
}

/* ---------- avatars ---------- */
// Updates the cards in place, so the search box keeps what you typed.
function markWorn(root = document) {
  root.querySelectorAll(".av").forEach(card => {
    const worn = !!(S.avatar && S.avatar.id === card.dataset.id);
    const button = card.querySelector(".wear");
    if (button.disabled === worn) return;
    card.classList.toggle("cur", worn);
    button.classList.toggle("main", !worn);
    button.disabled = worn;
    button.textContent = worn ? "Wearing now" : "Wear";
  });
}
let refillLibrary = () => {};
// Asks VRCXD without making any page wait, and shows what came back.
async function readVrcxd() {
  const list = await api.vrcxd_refresh();
  if (list) avatarList = list;
  if (page === "lib" && list) refillLibrary();
  // Only the note: a redraw would clear messages and choices elsewhere on the page.
  if ($("#vrcxd-note")) $("#vrcxd-note").textContent = api.vrcxd_status().note;
}
function library() {
  const box = el("input", {className: "wide", placeholder: "Search avatars"});
  const grid = el("div", {className: "avatars"});
  const watcher = new IntersectionObserver(seen => seen.forEach(entry => {
    if (!entry.isIntersecting) return;
    watcher.unobserve(entry.target);
    entry.target.prepend(thumb(entry.target.dataset.id));
  }));
  // Without VRCX there are no upload dates to sort by, and without VRCXD no authors.
  const sorts = SORTS.filter(s => !s[3] || S.settings[s[3]]);
  let order = sorts.find(s => s[0] === S.settings.sort) || sorts[0];
  const sorter = el("select", {title: "Sort by", onchange: e => {
    order = sorts.find(s => s[0] === e.target.value);
    S.settings.sort = order[0];
    api.set_setting("sort", order[0]);
    fill();
  }}, ...options(sorts.map(([value, text]) => [value, text]), order[0]));
  const dated = a => order[0] === "updated" ? "Updated " + day(a.updated)
    : order[0] === "new" || order[0] === "old" ? "Uploaded " + day(a.uploaded)
    : a.lastWorn ? "Worn " + day(a.lastWorn) : null;
  const fill = () => {
    const wanted = box.value.toLowerCase();
    const found = avatarList.filter(a => (a.name + " " + a.voice + " " + a.author).toLowerCase().includes(wanted));
    if (order[2]) found.sort(order[2]);
    grid.replaceChildren(...found.map(a => {
      const problem = el("div", {className: "warn"});
      const card = el("div", {className: "card av"},
        el("b", {textContent: a.name}),
        a.author && !a.own ? muted("By " + a.author) : null,
        dated(a) ? muted(dated(a)) : null,
        a.own || a.favorite ? el("div", {}, ...[a.own && "Yours", a.favorite && "Favorite"].filter(Boolean)
          .map(text => el("span", {className: "tag", textContent: text}))) : null,
        el("input", {value: a.voice, placeholder: `voice name, e.g. ${a.suggestion}`,
          onchange: async e => { a.voice = e.target.value; problem.textContent = await api.set_voice_name(a.id, a.voice); }}),
        problem,
        el("div", {className: "actions"},
          el("button", {className: "wear main", textContent: "Wear",
            onclick: async e => {
              const button = e.target;
              button.textContent = "Asked…";
              await api.wear(a.id);
              setTimeout(() => { if (!button.disabled) button.textContent = "Wear"; }, 3000);
            }}),
          el("button", {textContent: "Edit toggles", onclick: () => openEditor(a.id, "edit")})));
      card.dataset.id = a.id;
      return card;
    }));
    grid.querySelectorAll(".av").forEach(c => watcher.observe(c));
    markWorn(grid);
  };
  box.oninput = fill;
  fill();
  // Fresh details wait for the next look when you're busy with a card.
  refillLibrary = () => { if (!grid.contains(document.activeElement)) fill(); };
  const wake = S.settings.wake;
  return [
    pageHead(null, "Avatars", `Give an avatar a voice name, then say “${wake}, wear …”. “${wake}, switch back” returns to the last one.`),
    el("div", {className: "warn", id: "notice", textContent: S.notice || ""}),
    el("div", {className: "findbar"}, box, sorter), grid];
}

/* ---------- shared by Edit toggles and Presets ---------- */
async function openEditor(id, target = page === "presets" ? "presets" : "edit") {
  if (dirty && !confirm("Discard unsaved changes?")) { draw(); return; }
  const request = ++opening;
  const main = $("#page");
  main.inert = true;  // nothing on the old avatar can be typed into while the next one loads
  let data, list, values;
  try {
    [data, list] = await Promise.all([api.editor(id), api.avatars()]);
    values = data && request === opening ? await api.readings(data.id) : null;
  } finally {
    if (request === opening) main.inert = false;
  }
  if (request !== opening) return;  // you picked something else meanwhile
  editing = data;
  readings = values;
  avatarList = list;
  editError = data ? "" : "Couldn't read that avatar's file. Switch to it in VRChat, then try again.";
  dirty = false;
  editSel = presetSel = null;
  editCat = "";
  showPage(target);
}

function editorHead(current, ...actions) {
  const picker = el("select", {onchange: e => openEditor(e.target.value)},
    ...options(avatarList.map(a => [a.id, a.name]), current.id));
  return pageHead(thumb(current.id), picker, "Saved for this avatar ID.", ...actions);
}

// One Save covers both the Edit and Presets pages.
function saveButton(current) {
  const button = el("button", {id: "save", className: "main", textContent: "Save", disabled: !dirty, onclick: async () => {
    if (current.controls.some(c => c.custom && !c.removed && (!c.param || !c.name.trim()))) {
      alert("Each control you added needs a name and something to control."); return;
    }
    const unfinished = current.presets.find(p => !p.name.trim() || !(p.steps.length || (p.global && p.elsewhere?.length)));
    if (unfinished) {
      presetSel = unfinished;
      if (page === "presets") draw();
      alert("Each preset needs a name and at least one thing to change."); return;
    }
    const sent = revision;
    let reply;
    // Locked for the moment it takes, so nothing is changed on the copy being replaced.
    saving = true;
    $("#page").inert = true;
    try {
      reply = await api.save(current.id, current.controls, current.presets,
        {dragged: !!current.dragged, presets_dragged: !!current.presetsDragged, deleted: current.deleted || []});
    } catch (error) {
      reply = {ok: false, warning: `Couldn't save: ${error.message || error}. Your changes are still here, so try again.`};
    } finally {
      saving = false;
      $("#page").inert = false;
    }
    if (reply.ok && sent === revision && editing === current) {
      dirty = false;
      if (reply.editor) await adopt(reply.editor);
    }
    const shown = $("#save") || button;  // the page may have been redrawn
    shown.textContent = reply.ok ? "Saved ✓" : "Couldn't save";
    setTimeout(() => shown.textContent = "Save", 2000);
    const note = $("#savenote");  // gone if you moved to another page meanwhile
    if (note) note.textContent = reply.warning;
    else if (!reply.ok) alert(reply.warning);
  }});
  return button;
}
const saveNote = () => el("div", {className: "warn", id: "savenote"});

// Swap in the saved copy, keeping the same toggle and preset selected.
async function adopt(data) {
  const control = editSel?.param, preset = presetSel;
  editing = data;
  editSel = data.controls.find(c => c.param === control) || null;
  presetSel = preset && data.presets.find(p => p.name === preset.name.trim() && !!p.global === !!preset.global) || null;
  if (page === "edit" || page === "presets") await draw();
}

/* ---------- edit toggles ---------- */
function edit() {
  if (!editing) return [empty("Edit toggles", editError || "Pick an avatar on the Avatars page.")];
  const current = editing;
  const label = param => (current.params.find(p => p.param === param) || {}).label || "Choose what it controls…";
  // Says what type the chosen one is.
  const typed = param => {
    const p = current.params.find(x => x.param === param);
    return p ? `${p.label}  ·  ${p.type}` : label(param);
  };
  const fromAvatar = () => current.controls.filter(c => !c.custom && !c.removed);
  const inCat = cat => current.controls.filter(c =>
    cat === "removed" ? c.removed
    : c.removed ? false
    : cat === "added" ? c.custom
    : cat === "all" ? !c.custom
    : !c.custom && "menu:" + c.menu === cat);
  const left = el("div", {className: "pane left"});
  const middle = el("div", {className: "pane mid"});
  const right = el("div", {className: "pane right"});
  const rows = new Map();

  const settle = () => {
    const menus = [...new Set(fromAvatar().map(c => c.menu))];
    const known = ["all", "added", "removed", ...menus.map(m => "menu:" + m)];
    if (!known.includes(editCat)) editCat = menus.length ? "menu:" + menus[0] : "added";
    const list = inCat(editCat);
    if (!list.includes(editSel)) editSel = list[0] || null;
  };
  const renderAll = () => { settle(); renderCats(); renderList(); renderInspector(); paintReadings(); };
  const addControl = () => {
    const control = {param: "", name: "", also: [], menu: "Added", use: true, custom: true};
    current.controls.push(control);
    editCat = "added";
    editSel = control;
    changed();
    renderAll();
  };

  const renderCats = () => {
    const entry = (cat, text, count) => el("button", {className: "cat" + (cat === editCat ? " on" : ""),
      onclick: () => { editCat = cat; editSel = null; middle.scrollTop = 0; renderAll(); }},
      el("span", {textContent: text}), muted(count));
    const counts = new Map();
    fromAvatar().forEach(c => counts.set(c.menu, (counts.get(c.menu) || 0) + 1));
    left.replaceChildren(
      el("div", {className: "heading", textContent: "From the avatar"}),
      entry("all", "All toggles", fromAvatar().length),
      ...[...counts].map(([menu, count]) => entry("menu:" + menu, menu, count)),
      el("div", {className: "heading", textContent: "Yours"}),
      entry("added", "Added by you", inCat("added").length),
      entry("removed", "Removed", inCat("removed").length));
  };

  const select = c => {
    rows.get(editSel)?.classList.remove("sel");
    editSel = c;
    rows.get(c)?.classList.add("sel");
    renderInspector();
    paintReadings();
  };
  const listRow = c => {
    const row = el("div", {className: "item" + (c === editSel ? " sel" : "") + (c.use === false ? " off" : ""), tabIndex: 0,
      onclick: () => select(c),
      onkeydown: e => { if (e.target === row && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); select(c); } }},
      el("span", {className: "name", textContent: c.name || "(new control)"}),
      c.extra?.length ? el("span", {className: "tag", textContent: `+${c.extra.length}`, title: "Changes more than one thing"}) : null,
      c.shared ? el("span", {className: "tag", textContent: "All avatars"}) : null,
      c.use === false ? el("span", {className: "muted", textContent: "voice off"}) : null,
      reading(c),
      c.removed ? el("button", {textContent: "Restore", onclick: e => {
        e.stopPropagation(); c.removed = false; changed(); renderAll();
      }}) : null);
    rows.set(c, row);
    if (!c.removed) sortable(row, c, order => {
      if (rearrange(current.controls, order)) { current.dragged = true; changed(); }
    });
    return row;
  };
  // Renaming a menu takes effect at once, so it waits until there's nothing unsaved.
  const menuName = menu => {
    if (menu === "Other") return null;
    const input = el("input", {value: menu, maxLength: 40, ariaLabel: "Menu name",
      title: "Applies on every avatar with this menu. Leave empty for the original name."});
    const rename = async () => {
      if (input.value.trim() === menu) return;
      if (dirty) { alert("Save your changes first, then rename the menu."); return; }
      // Only the menus behind what you see here, so a look-alike elsewhere isn't renamed.
      const originals = [...new Set(inCat(editCat).map(c => c.menu_was || menu))];
      const taken = input.value.trim();
      if (fromAvatar().some(c => c.menu === taken && !originals.includes(c.menu_was))) {
        alert(`This avatar already has a menu called ${taken}.`); return;
      }
      const reply = await api.rename_menu(originals, input.value);
      const data = await api.editor(current.id);
      if (!data || editing !== current) return;
      editCat = "menu:" + reply.name;
      await adopt(data);
      const note = $("#savenote");
      if (note) note.textContent = reply.warning;
    };
    input.onkeydown = e => { if (e.key === "Enter") rename(); };
    return el("div", {className: "menuname"}, input, el("button", {textContent: "Rename menu", onclick: rename}));
  };
  const renderList = () => {
    rows.clear();
    const list = inCat(editCat);
    const nothing = text => el("p", {className: "muted", textContent: text});
    let content;
    if (editCat === "all") content = [foldButtons(), ...groups("edit:" + current.id, list, l => l.map(listRow))];
    else if (editCat === "added") content = [...list.map(listRow),
      list.length ? null : nothing("Nothing added yet."),
      el("div", {className: "buttons"}, el("button", {textContent: "+ Add control", onclick: addControl}))];
    else if (editCat === "removed") content = list.length ? list.map(listRow) : [nothing("Nothing removed.")];
    else content = [menuName(editCat.slice(5)), el("div", {className: "tools"}, el("button", {className: "remove-all", textContent: `Remove all of ${editCat.slice(5)}`, onclick: () => {
      if (list.some(c => c.shared) && !confirm("Some of these are set for all avatars, so they'd be removed from all of them when you press Save. Continue?")) return;
      list.forEach(c => c.removed = true); changed(); renderAll();
    }})), ...list.map(listRow)];
    middle.replaceChildren(...content.filter(Boolean));
  };

  const renderInspector = () => {
    const c = editSel;
    if (!c) { right.replaceChildren(muted("Pick a toggle to change it.")); return; }
    const wake = S.settings.wake;
    const title = el("h1", {textContent: c.name || "New control"});
    const example = el("div", {className: "example say"});
    const describe = () => {
      const name = (c.name || "name").toLowerCase();
      example.textContent = c.use === false ? "Voice is off for this one."
        : `“${wake}, ${name} ${c.type === "Float" ? "fifty percent" : c.type === "Int" ? "three" : "on"}”`;
    };
    const row = () => rows.get(c);
    let target = muted(label(c.param));
    if (c.custom) {
      target = el("button", {id: "target", className: "target", textContent: typed(c.param),
        onclick: () => pickControl(current, c, p => {
          if (p.param !== c.param) {  // the same one again changes nothing
            // Extras of another type couldn't take the same value, so they go.
            const kinds = new Map(current.params.map(x => [x.param, x.type]));
            c.extra = (c.extra || []).filter(e => e !== p.param && (p.type === c.type || kinds.get(e) === p.type));
            Object.assign(c, {param: p.param, address: p.address, type: p.type});
            delete c.source;
            changed(); renderAll();
          }
          $("#target")?.focus();
        })});
    }
    // Other things that change along with it.
    const extraRow = name => {
      const there = (c.more || []).find(m => m.saved === name)?.param ?? name;  // its tag here
      const p = current.params.find(x => x.param === there);
      const toggle = current.controls.find(o => o !== c && o.param === there && o.name && !o.removed);
      const shown = toggle?.name || p?.label || name.split("/").pop();
      return el("div", {className: "extra", title: p ? p.label : "This avatar doesn't have it"},
        el("span", {className: p ? "name" : "name muted", textContent: shown}),
        p ? reading(p) : muted("not on this avatar"),
        el("button", {textContent: "✕", title: "Stop changing it", ariaLabel: `Remove ${shown}`,
          onclick: () => { c.extra = c.extra.filter(e => e !== name); changed(); renderAll(); }}));
    };
    const addExtra = el("button", {id: "addextra", textContent: "+ Add another", disabled: !c.param,
      title: c.param ? "Something else that changes along with it" : "Choose what it controls first",
      onclick: () => pickControl(current, c, chosen => {
        c.extra = [...(c.extra || []), ...chosen.map(p => p.param)];
        changed(); renderAll();
        $("#addextra")?.focus();
      }, true)});
    const extras = [field("Also changes"), ...(c.extra || []).map(extraRow),
      (c.extra || []).length ? el("p", {className: "muted hint", textContent: "They all get the same value. For different values, use a preset."}) : null,
      el("div", {className: "buttons"}, addExtra)].filter(Boolean);
    const setting = (text, control, hint) => el("div", {className: "kv", title: hint || ""}, el("span", {textContent: text}), control);
    describe();
    right.replaceChildren(
      title,
      field("Name you say"),
      el("input", {value: c.name, placeholder: "name", oninput: e => {
        c.name = e.target.value;
        title.textContent = c.name || "New control";
        const shown = row()?.querySelector(".name");
        if (shown) shown.textContent = c.name || "(new control)";
        describe(); changed();
      }}),
      field("Other words"),
      el("input", {value: (c.also || []).join(", "), placeholder: "comma separated",
        oninput: e => { c.also = e.target.value.split(","); changed(); }}),
      field("Controls"),
      target,
      ...extras,
      setting("Current value", reading(c)),
      setting("Voice can use it", switcher(c.use !== false, on => { c.use = on; changed(); renderList(); describe(); paintReadings(); })),
      setting("All avatars", switcher(!!c.shared, on => { c.shared = on; changed(); renderList(); paintReadings(); }),
        "Its name, other words, extras, voice setting and removal apply on every avatar that has it"),
      field("To change it, say"),
      example,
      el("div", {className: "buttons"},
        el("button", {textContent: "Test", disabled: !c.param, title: "Switches it in game. Press again to switch back.",
          onclick: async e => {
            const button = e.target;
            button.textContent = await api.try_param(current.id, c.param, c.extra || []);
            setTimeout(() => button.textContent = "Test", 1200);
          }}),
        c.removed
          ? el("button", {textContent: "Restore", onclick: () => { c.removed = false; changed(); renderAll(); }})
          : el("button", {className: "remove", textContent: "Remove", onclick: () => {
              const question = c.shared
                ? (c.custom ? `Delete "${c.name}" from all avatars?` : `"${c.name}" is set for all avatars. Remove it from all of them?`) + " It happens when you press Save."
                : c.custom && (c.name || c.param) ? `Delete "${c.name || "this control"}"? Controls you added can't be restored.` : "";
              if (question && !confirm(question)) return;
              // Move on to the neighbour, so clearing out junk is quick.
              const list = inCat(editCat), at = list.indexOf(c);
              if (c.custom && c.shared) (current.deleted ||= []).push(c.source || c.param);
              if (c.custom) current.controls.splice(current.controls.indexOf(c), 1);
              else c.removed = true;
              editSel = list[at + 1] || list[at - 1] || null;
              changed(); renderAll();
            }})));
  };

  const reset = el("button", {textContent: "Reset names", title: "Back to the automatic names", onclick: async () => {
    if (!confirm("Reset the menu toggles? Your renames, other words and extra things on a toggle go, voice is turned back on and removed toggles return. Controls you added, rows set to All avatars and your presets stay. Nothing is saved until you press Save.")) return;
    const fresh = await api.defaults(current.id);
    if (!fresh || editing !== current) return;
    const mine = current.controls.filter(c => c.custom || c.shared || c.source);
    const taken = new Set(mine.map(c => c.param));
    const was = new Map(current.controls.map((c, i) => [c.param, i]));
    const at = c => was.get(c.param) ?? was.size;  // your order stays
    current.controls = [...fresh.filter(c => !taken.has(c.param)), ...mine].sort((a, b) => at(a) - at(b));
    editSel = null;
    changed(); draw();
  }});
  settle(); renderCats(); renderList(); renderInspector();
  return [
    editorHead(current, reset, el("button", {textContent: "+ Add control", onclick: addControl}), saveButton(current)),
    saveNote(),
    el("div", {className: "split"}, left, grip("editLeft", left), middle, grip("editRight", right, -1), right)];
}

/* ---------- presets ---------- */
function presets() {
  if (!editing) return [empty("Presets", editError || "Pick an avatar on the Avatars page.")];
  const current = editing;
  const usable = current.controls.filter(c => !c.removed && c.param && c.name);
  const worn = S.avatar && S.avatar.id === current.id;
  if (!current.presets.includes(presetSel)) presetSel = current.presets[0] || null;
  const stepFor = (preset, c) => preset.steps.find(s => s.param === c.param);
  const setStep = (preset, c, value) => {
    preset.steps = preset.steps.filter(s => s.param !== c.param);
    if (value !== null) preset.steps.push({param: c.param, value, ...(c.type === "Int" ? {int: true} : {})});
    changed();
  };
  // A plain sentence of what the preset does, kept up to date as you choose.
  const describe = preset => {
    const chosen = usable.map(c => [c, stepFor(preset, c)]).filter(([, step]) => step);
    const names = wanted => chosen.filter(([c, s]) => c.type === "Bool" && !!s.value === wanted).map(([c]) => c.name);
    const amounts = chosen.filter(([c]) => c.type !== "Bool").map(([c, s]) =>
      `${c.name} ${c.type === "Float" ? Math.round(s.value * 100) + "%" : Number(s.value)}`);
    return [names(true).length && `Turns on: ${names(true).join(", ")}`,
            names(false).length && `Turns off: ${names(false).join(", ")}`,
            amounts.length && `Sets: ${amounts.join(", ")}`].filter(Boolean).join("  ·  ")
      || (preset.global && preset.elsewhere?.length ? "Nothing on this avatar." : "Nothing chosen yet.");
  };

  const added = preset => { current.presets.push(preset); presetSel = preset; changed(); draw(); };
  // The copy sits right under the original. It needs its own phrase to be sayable,
  // so it gets "... copy" and leaves the other phrases behind.
  const clone = preset => {
    const taken = new Set(current.presets.map(p => p.name.trim().toLowerCase()));
    const base = preset.name.trim();
    let name = base && `${base} copy`;
    for (let n = 2; name && taken.has(name.toLowerCase()); n++) name = `${base} copy ${n}`;
    const copy = {name, also: [], steps: preset.steps.map(step => ({...step})), global: preset.global,
      shown: {...preset.shown}, elsewhere: [...(preset.elsewhere || [])]};
    current.presets.splice(current.presets.indexOf(preset) + 1, 0, copy);
    presetSel = copy;
    changed(); draw();
  };

  const left = el("div", {className: "pane left"});
  const middle = el("div", {className: "pane mid"});
  const right = el("div", {className: "pane right"});
  const preset = presetSel;

  let itemName, itemSummary;  // the selected preset's line, updated as you edit
  left.replaceChildren(el("div", {className: "heading", textContent: "Presets"}), ...current.presets.map(p => {
    const name = el("span", {textContent: p.name.trim() || "(unnamed)"});
    const summary = el("span", {className: "muted", textContent: describe(p)});
    if (p === preset) { itemName = name; itemSummary = summary; }
    return el("button", {className: "cat preset" + (p === preset ? " on" : ""), title: describe(p),
      onclick: () => { presetSel = p; draw(); }},
      el("span", {className: "line"}, name, p.global ? el("span", {className: "tag", textContent: "All"}) : null), summary);
  }), el("div", {className: "buttons"},
    el("button", {textContent: "+ New preset", onclick: () => added({name: "", also: [], steps: []})}),
    el("button", {className: "needs-worn", textContent: "+ From what I'm wearing", disabled: !worn, title: worn ? "" : "Wear this avatar to use it",
      onclick: async () => {
        const values = await api.current_values(current.id);
        if (!values) { alert("Wear this avatar first."); return; }
        added({name: "", also: [], steps: usable.filter(c => c.param in values).map(c => ({param: c.param,
          value: c.type === "Float" ? values[c.param] : c.type === "Int" ? Number(values[c.param]) : !!values[c.param],
          ...(c.type === "Int" ? {int: true} : {})}))});
      }})));
  left.querySelectorAll(".preset").forEach((row, i) =>
    sortable(row, current.presets[i], order => {
      if (rearrange(current.presets, order)) { current.presetsDragged = true; changed(); }
    }));

  if (!preset) {
    middle.replaceChildren(el("p", {className: "muted",
      textContent: `A preset sets several things with one phrase. Press “+ New preset”, then say “${S.settings.wake},” and its phrase.`}));
    right.replaceChildren();
  } else {
    const sentence = el("div", {textContent: describe(preset)});
    const counts = [];
    const update = () => {
      sentence.textContent = itemSummary.textContent = describe(preset);
      counts.forEach(refreshCount => refreshCount());
    };
    const stepRow = c => {
      const row = el("div", {className: "steprow"});
      const mark = () => row.classList.toggle("changed", !!stepFor(preset, c));
      const paint = () => {
        const step = stepFor(preset, c);
        const scale = c.type === "Float" ? 100 : 1, top = c.type === "Float" ? 100 : 255;
        const choice = c.type !== "Bool"
          ? el("input", {type: "number", min: 0, max: top, placeholder: "no change", title: `0 to ${top}, or blank to leave it alone`,
              value: step ? Math.round(step.value * scale) : "",
              oninput: e => { setStep(preset, c, e.target.value === "" ? null : Math.min(top, Math.max(0, +e.target.value)) / scale); mark(); update(); }})
          : el("div", {className: "seg"}, ...[["No change", null, ""], ["On", true, "on"], ["Off", false, "off"]].map(([text, value, kind]) => {
              const picked = value === null ? !step : !!step && !!step.value === value;
              return el("button", {textContent: text, className: picked ? `pick ${kind}` : "",
                onclick: () => { setStep(preset, c, value); paint(); update(); }});
            }));
        row.replaceChildren(el("span", {textContent: c.name}), choice);
        mark();
      };
      paint();
      return row;
    };
    middle.replaceChildren(foldButtons(), ...groups("preset:" + current.id, usable, list => list.map(stepRow), {
      openIf: list => list.some(c => stepFor(preset, c)),
      note: list => {
        const note = el("span", {className: "changes"});
        const count = () => {
          const set = list.filter(c => stepFor(preset, c)).length;
          note.textContent = set ? `${set} will change` : "";
        };
        counts.push(count);
        count();
        return note;
      }}));

    const elsewhere = preset.global && preset.elsewhere?.length ? preset.elsewhere : [];
    right.replaceChildren(...[
      field("Phrase to say"),
      el("input", {value: preset.name, placeholder: "e.g. beach day",
        oninput: e => { preset.name = e.target.value; itemName.textContent = preset.name.trim() || "(unnamed)"; changed(); }}),
      field("Other phrases"),
      el("input", {value: preset.also.join(", "), placeholder: "comma separated",
        oninput: e => { preset.also = e.target.value.split(","); changed(); }}),
      el("div", {className: "kv", title: "Matches the same parameter, or a toggle with the same name"},
        el("span", {textContent: "Use on every avatar"}),
        switcher(!!preset.global, on => { preset.global = on; changed(); draw(); })),
      elsewhere.length ? field("Also set, for avatars that have them") : null,
      elsewhere.length ? el("div", {className: "others"}, ...elsewhere.map(step => el("button", {title: "Take it out of this preset",
        textContent: `${step.name || step.param.split("/").pop()} ${typeof step.value === "boolean" ? (step.value ? "on" : "off") : step.int ? step.value : Math.round(step.value * 100) + "%"}  ✕`,
        onclick: () => {
          preset.elsewhere = preset.elsewhere.filter(o => o !== step);
          changed(); draw();
        }}))) : null,
      field("This preset"),
      sentence,
      el("div", {className: "buttons"},
        el("button", {className: "needs-worn", textContent: "Try", disabled: !worn, title: worn ? "Apply it now" : "Wear this avatar to try it",
          onclick: async e => {
            const button = e.target;
            const reply = await api.apply_preset(current.id, preset.name || "(unnamed)", preset.steps,
              Object.fromEntries(current.controls.map(c => [c.param, c.extra || []])));
            button.textContent = reply.ok ? "Sent" : "Try";
            const note = $("#savenote");
            if (note) note.textContent = reply.ok ? "" : reply.message;
            setTimeout(() => button.textContent = "Try", 1200);
          }}),
        el("button", {textContent: "Duplicate", title: "Make a copy to change", onclick: () => clone(preset)}),
        el("button", {className: "remove", textContent: "Delete", onclick: () => {
          if (!confirm(`Delete the preset "${preset.name || "(unnamed)"}"?` + (preset.global ? " It's removed from every avatar when you press Save." : ""))) return;
          current.presets.splice(current.presets.indexOf(preset), 1); changed(); draw();
        }}))].filter(Boolean));
  }
  return [
    editorHead(current, saveButton(current)),
    saveNote(),
    el("div", {className: "split presets"}, left, grip("presetLeft", left), middle, grip("presetRight", right, -1), right)];
}

/* ---------- voice, themes, activity ---------- */
const setSetting = (key, value) => api.set_setting(key, value).then(refresh);

const SOUNDS = [
  ["heard", "Wake word heard", "When you say just the wake word and it's now listening. Only with “Stay awake”."],
  ["asleep", "Stopped listening", "The wait ran out, or you said “stop listening”. Only with “Stay awake”."],
  ["done", "Command done", "The command was carried out."],
  ["failed", "Command not done", "It heard your wake word but couldn't do what followed."],
  ["error", "Something's wrong", "The microphone is lost, or VRChat can't be found."],
];

async function voicePage() {
  const [mics, mic, outputs, output] = await Promise.all(
    [api.microphones(), api.default_microphone(), api.speakers(), api.default_speaker()]);
  const row = (label, control) => el("div", {className: "set"}, el("span", {textContent: label}), control);
  const devices = (key, found, current) => {
    const chosen = S.settings[key];
    const gone = chosen && !found.includes(chosen) ? [[chosen, chosen + " (not connected)"]] : [];
    return el("select", {id: "device-" + key, onchange: e => setSetting(key, e.target.value)},
      ...options([["", current ? `System default: ${current}` : "System default"], ...gone, ...found.map(d => [d, d])], chosen));
  };
  const tick = (key, text) => {
    const box = el("input", {type: "checkbox", id: key, checked: S.settings[key],
      onchange: e => setSetting(key, e.target.checked).then(draw)});
    return el("label", {className: "check"}, box, text);
  };
  const seconds = el("input", {type: "number", id: "wait", min: 1, max: 30, step: 1, value: S.settings.wait,
    disabled: S.settings.forever,
    onchange: e => {
      const n = Math.round(Number(e.target.value));
      // An empty box keeps the old number rather than becoming one second.
      (e.target.value && n ? setSetting("wait", Math.min(30, Math.max(1, n))) : refresh()).then(draw);
    }});
  const percent = el("span", {className: "muted", textContent: S.settings.volume + "%"});
  const volume = el("input", {type: "range", id: "volume", min: 0, max: 100, step: 5, value: S.settings.volume,
    oninput: e => { percent.textContent = e.target.value + "%"; },
    onchange: e => setSetting("volume", Number(e.target.value)).then(() => api.play_sound("done"))});
  return [
    pageHead(null, "Audio", "Resume enables continuous listening until paused or closed."),
    el("div", {className:"card narrow"},
      muted("Record uses " + (window.providers.stt || "local Vosk") + ". Continuous listening uses offline Vosk by default."),
      window.providers.stt ? row("Send every detected utterance to " + window.providers.stt, tick("remote", "Enable")) : null,
      window.providers.tts ? row("Send confirmation text to " + window.providers.tts, tick("feedback", "Kokoro Heart")) : null),
    el("div", {className: "card narrow"},
      row("Wake word", el("input", {value: S.settings.wake, onchange: e => setSetting("wake", e.target.value)})),
      row("When to listen", el("select", {id: "mode", onchange: e => setSetting("mode", e.target.value).then(draw)},
        ...options([["each", "Wake word before each command"], ["stay", "Stay awake after the wake word"]], S.settings.mode))),
      ...(S.settings.mode === "stay" ? [row("Seconds to stay awake (up to 30)",
        el("div", {className: "inline"}, tick("forever", "No time limit"), seconds))] : []),
      row("“Stay awake” and “stay awake off” by voice", tick("stay_commands", "Allow")),
      row("Microphone", devices("mic", mics, mic)),
      window.providers.stt && S.settings.whisper ? row("Send retries to " + window.providers.stt + " instead of local Whisper",tick("retryRemote","Enable")) : null,
      el("div", {className: "set"},
        el("div", {className: "grow"}, el("div", {textContent: "Second try with Whisper"}),
          el("div", {className: "muted", textContent: "Retry unclear commands after the wake word with Whisper Base English on this PC."})),
        switcher(S.settings.whisper, on => setSetting("whisper", on).then(draw), "Second try with Whisper"))),
    el("div", {className: "warn narrow", id: "whisper-problem", textContent: S.status.whisper || ""}),
    el("div", {className: "card narrow"},
      row("Sound output", devices("speaker", outputs, output)),
      row("Volume", el("div", {className: "volume"}, volume, percent)),
      ...SOUNDS.map(([key, name, note]) => el("div", {className: "set"},
        el("div", {className: "grow"}, el("div", {textContent: name}), el("div", {className: "muted", textContent: note})),
        el("button", {textContent: "Play", title: "Hear it", onclick: () => api.play_sound(key)}),
        switcher(S.settings["sound_" + key], on => setSetting("sound_" + key, on).then(draw), name)))),
    el("div", {className: "warn narrow", id: "sound-problem", textContent: S.status.sound || ""}),
    el("p", {className: "muted narrow", textContent: "Say “glasses on”, “glasses off” or just “glasses” to flip. Sliders take a number: “muscle tone fifty”, “muscle tone fifty percent” or “set muscle tone to fifty”. “Undo” takes back your last command."})];
}

function themesPage() {
  return [
    pageHead(null, "Themes", "Click one to use it."),
    el("div", {className: "card narrow"}, el("div", {className: "set"}, el("span", {textContent: "Text and button size"}),
      el("div", {className: "seg"}, ...SIZES.map(([id, name]) => el("button", {textContent: name,
        className: (S.settings.size || "") === id ? "pick on" : "",
        onclick: () => setSetting("size", id).then(draw)}))))),
    el("div", {className: "themes"}, ...THEMES.map(([id, name, note]) => {
      const card = el("button", {className: "theme" + (S.settings.theme === id ? " cur" : ""),
        onclick: () => setSetting("theme", id).then(draw)},
        el("span", {className: "prev"}, el("i"), el("div", {}, el("span"), el("span", {className: "no"}), el("span"))),
        el("b", {textContent: name}), el("div", {className: "muted", textContent: note}));
      card.dataset.theme = id;  // shows itself in its own colours
      return card;
    }))];
}

function logPage() {
  return [
    pageHead(null, "Activity", "What the app heard and did, newest first.",
      el("button", {id: "clear", textContent: "Clear", disabled: !S.log.length,
        onclick: () => api.clear_log().then(refresh)})),
    S.log.length ? el("div", {className: "card narrow"}, ...S.log.map(l => el("div", {className: "set"},
      el("span", {textContent: `${l.time}  ${l.said ? "“" + l.said + "”" : ""}`}), muted(l.result))))
      : el("p", {className: "muted", textContent: "Nothing yet."})];
}

/* ---------- permissions, and the warning shown when the app opens ---------- */
const PERMISSIONS = [
  ["fix_files", "Fix colour-coded menus",
    "Edits VRChat's avatar OSC files so toggles on colour-coded menus respond. The originals are kept."],
  ["use_vrcx", "Use VRCX for pictures and upload dates",
    "Reads VRCX's database (your VRCX data isn't changed) and downloads avatar pictures from VRChat."],
];

// Presets, names and voice names as a file. docs/portable-format.md says what is in it.
function setupCard() {
  const note = el("div", {className: "muted"});
  const show = work => work.catch(e => { note.textContent = String(e.message || e); });
  const one = [S.avatar?.loaded ? S.avatar : null, editing].filter(Boolean);
  const which = el("select", {ariaLabel: "What to export"}, ...options([["", "Everything"],
    ...new Map(one.map(a => [a.id, `Only ${a.name}`]))], ""));
  return el("div", {className: "card narrow"},
    el("b", {textContent: "Presets and names"}),
    el("p", {className: "muted", textContent: "Share or back up your presets, toggle names and avatar voice names. Your settings and messages stay out of the file."}),
    el("div", {className: "inline"}, which,
      el("button", {textContent: "Export…", onclick: () => show(api.export_setup(which.value).then(text => {
        note.textContent = text && dirty ? text + ". Your unsaved edits aren't in it." : text;
      }))}),
      el("button", {textContent: "Import…", onclick: () => show(api.read_setup().then(found => {
        note.textContent = "";
        if (found) importSetup(found);
      }))})),
    note);
}
const SETUP_PARTS = [["aliases", "Avatar voice names"], ["controls", "Toggles"], ["presets", "Presets"],
  ["menus", "Menu names"], ["renames", "Toggle names for all avatars"], ["layouts", "Avatar layouts"]];
// What the file wanted and didn't get, in words.
const setupLeftOut = ({reserved, clashing, automatic}) => [
  reserved && `Left out ${reserved} because V2OSC's own commands use those words.`,
  clashing && `Left out ${clashing} because they would change what your own phrases do.`,
  automatic && `Left out ${automatic} because your Automatic page uses that preset name, so it would run by itself.`,
].filter(Boolean);
function importSetup({file, summary}) {
  let mode = "keep", done = false;
  const {counts, avatars, added, conflicts} = summary;
  const line = text => el("p", {textContent: text});
  const problem = el("div", {className: "warn"});
  const go = el("button", {className: "main", textContent: "Import", onclick: async () => {
    go.disabled = cancel.disabled = true;
    try {
      const {summary: result, backup, paused} = await api.apply_setup(file, mode);
      done = true;
      box.replaceChildren(el("h1", {textContent: "Imported"}),
        line(`Added ${result.added}` + (result.conflicts ? mode === "replace" ? `, replaced ${result.conflicts}.` : `, kept ${result.conflicts} of yours.` : ".")),
        ...setupLeftOut(result).map(line),
        paused ? line("Listening is paused. Press Resume to go on.") : "",
        backup ? line(`Your old profile is saved as ${backup} in %LOCALAPPDATA%\\V2OSC-Rust.`) : "",
        el("div", {className: "pickfoot"}, el("button", {className: "main", textContent: "Close", onclick: () => box.close()})));
    } catch (e) {
      problem.textContent = `Couldn't import: ${e.message || e}. Nothing was changed.`;
      cancel.disabled = false;
      allow();
    }
  }});
  const allow = () => { go.disabled = !added && !(mode === "replace" && conflicts); };
  const cancel = el("button", {textContent: "Cancel", onclick: () => box.close()});
  const box = el("dialog", {id: "import-setup"},
    el("h1", {textContent: "Import presets and names"}),
    line(`This file covers ${avatars} avatar${avatars === 1 ? "" : "s"}.` + (added || conflicts ? "" : " There's nothing new in it.")),
    ...SETUP_PARTS.filter(([key]) => counts[key].added || counts[key].conflicts).map(([key, name]) =>
      el("div", {className: "set"}, el("span", {textContent: name}),
        muted([counts[key].added && `${counts[key].added} new`, counts[key].conflicts && `${counts[key].conflicts} different from yours`].filter(Boolean).join(", ")))),
    ...setupLeftOut(summary).map(line),
    conflicts ? el("div", {className: "set"}, el("span", {textContent: "Where they differ"}),
      el("select", {ariaLabel: "Where they differ", onchange: e => { mode = e.target.value; allow(); }},
        ...options([["keep", "Keep mine"], ["replace", "Replace matching"]], mode))) : null,
    line("Your profile is backed up first." + (dirty ? " Your unsaved edits will be lost." : "")),
    problem,
    el("div", {className: "pickfoot"}, cancel, go));
  // Every page still shows the old setup, so start afresh.
  box.onclose = () => { box.remove(); if (done) location.reload(); };
  box.oncancel = e => { if (cancel.disabled && !done) e.preventDefault(); };
  allow();
  document.body.append(box);
  box.showModal();
}

async function permissionsPage() {
  const vrcx = await api.vrcx_status();
  const vrcxd = api.vrcxd_status();
  const problem = el("div", {className: "warn"});
  const choose = async forget => {
    const message = await api.choose_vrcx(forget);
    if (message == null) return;
    if (message) { problem.textContent = message; return; }
    Object.keys(pics).forEach(id => delete pics[id]);
    await draw();
  };
  return [
    pageHead(null, "Permissions", "What V2OSC may touch outside its own folder. Changes apply straight away."),
    el("div", {className:"card narrow"},
      el("b",{textContent:"Python settings"}),
      el("p",{className:"muted",textContent:api.importedFrom ? "Imported from "+api.importedFrom : "Choose the folder containing settings.json and avatars. The original files stay untouched."}),
      el("button",{textContent:"Import Python settings…",onclick:()=>api.importPython().catch(e=>problem.textContent=String(e))})),
    setupCard(),
    el("div", {className: "card narrow"}, ...PERMISSIONS.map(([key, name, note]) =>
      el("div", {className: "set"},
        el("div", {className: "grow"}, el("div", {textContent: name}), el("div", {className: "muted", textContent: note})),
        switcher(S.settings[key], on => {
          Object.keys(pics).forEach(id => delete pics[id]);
          setSetting(key, on).then(draw);
        }, name)))),
    el("div", {className: "card narrow"}, el("div", {className: "set"},
      el("div", {className: "grow"}, el("div", {textContent: "VRCX location"}),
        el("div", {className: "warn", textContent: vrcx.problem || ""}),
        el("div", {className: "muted", textContent: !S.settings.use_vrcx || vrcx.path ? vrcx.text : vrcx.problem ? "" : "No database found. Choose it here."})),
      el("button", {textContent: "Choose file…", disabled: !S.settings.use_vrcx, onclick: () => choose(false)}),
      el("button", {textContent: "Find automatically", disabled: !S.settings.use_vrcx || !vrcx.chosen, onclick: () => choose(true)}))),
    ...(vrcxd.origin || vrcxd.problem ? [el("div", {className: "card narrow"}, el("div", {className: "set"},
      el("div", {className: "grow"}, el("div", {textContent: "Use VRCXD for avatar authors and last worn dates"}),
        el("div", {className: "muted", textContent: vrcxd.problem ? "Can't use it. " + vrcxd.problem + "."
          : `Reads your avatar list from ${vrcxd.origin}. Nothing there is changed.`}),
        el("div", {className: "muted", id: "vrcxd-note", textContent: vrcxd.note})),
      vrcxd.origin ? switcher(S.settings.use_vrcxd, on => {
        setSetting("use_vrcxd", on).then(() => { const reading = on && readVrcxd(); draw(); return reading; });
      }, "Use VRCXD") : null))] : []),
    problem];
}

async function showWelcome() {
  const vrcx = await api.vrcx_status();
  const never = el("input", {type: "checkbox"});
  const line = text => el("p", {textContent: text});
  const ticks = {};
  const box = el("dialog", {id: "welcome"},
    el("h1", {textContent: "Before you start"}),
    line("This is the Rust edition of V2OSC. It communicates with VRChat through OSC."),
    line("The microphone starts paused. Record uses the displayed transcription service when configured. Check Audio for remote listening, retries and spoken confirmations."),
    line("It's been tested, but AI gets things wrong and there are no guarantees. Use it at your own risk."),
    line("Found a problem or have a question? Message projectvr on Discord."),
    el("p", {}, el("b", {textContent: "Allow V2OSC to:"})),
    ...PERMISSIONS.map(([key, name, note]) => {
      ticks[key] = el("input", {type: "checkbox", id: "allow-" + key, checked: S.settings[key]});
      return el("label", {className: "allow"}, ticks[key], el("span", {}, el("div", {textContent: name}),
        el("div", {className: "muted", textContent: note + (key === "use_vrcx" ? " " + (vrcx.problem || vrcx.text) : "")})));
    }),
    line("Both are optional, and you can change them later on the Permissions page."),
    el("div", {className: "set"},
      el("label", {}, never, " Don't show this again"),
      el("button", {className: "main", textContent: "Continue", autofocus: true, onclick: () => box.close()})));
  never.id = "never";
  box.onclose = async () => {
    for (const [key, tick] of Object.entries(ticks)) await api.set_setting(key, tick.checked);
    if (never.checked) await api.set_setting("skip_welcome", true);
    box.remove();
    await refresh();
    draw();
  };
  document.body.append(box);
  box.showModal();
}

/* ---------- drawing and keeping up to date ---------- */
const VIEWS = {now, lib: library, edit, presets, game: gamePage, chat: chatPage, auto: autoPage, voice: voicePage, themes: themesPage, log: logPage, perms: permissionsPage};

async function draw() {
  const wanted = page;
  const content = await VIEWS[wanted]();
  if (wanted !== page) return;
  const main = $("#page");
  const focused = document.activeElement?.id;
  const {selectionStart: from, selectionEnd: to, selectionDirection: way} = document.activeElement || {};
  // Each pane of a split view keeps its place through a redraw.
  const places = [...main.querySelectorAll(".pane")].map(p => p.scrollTop);
  const place = main.scrollTop;
  main.classList.toggle("fill", !!editing && (wanted === "edit" || wanted === "presets"));
  main.replaceChildren(...content);
  main.scrollTop = place;
  main.querySelectorAll(".pane").forEach((p, i) => { p.scrollTop = places[i] || 0; });
  if (focused) {
    const again = document.getElementById(focused);
    again?.focus();
    if (again && typeof from === "number") again.setSelectionRange(from, to, way);
  }
  paintReadings();
  paintLive();
}

function showPage(p) {
  if (p !== page) $("#page").replaceChildren();  // a new page starts at the top
  // Unlocks a page left while an avatar was still loading; a save keeps its lock.
  $("#page").inert = saving && (p === "edit" || p === "presets");
  page = p;
  drawn = "";
  dragging = false;
  document.querySelectorAll("#nav button").forEach(b => b.classList.toggle("on", b.dataset.p === p));
  draw();
}

async function show(p) {
  const request = ++opening;  // a newer click cancels anything still loading
  if (p === "lib") {
    const list = await api.avatars();
    if (request !== opening) return;
    avatarList = list;
    readVrcxd();
  }
  if (p === "edit" || p === "presets") {
    // Moving between Edit and Presets keeps the avatar you picked. Coming from
    // elsewhere with nothing unsaved, they open the one you're wearing.
    const staying = (page === "edit" || page === "presets") && editing;
    if (!staying && !dirty && S && S.avatar) return openEditor(S.avatar.id, p);
  }
  showPage(p);
}

const rivalBar = el("div", {id: "rival", className: "warn", role: "alert"});
let rivalText = "";
$("#typed").after(rivalBar);
async function refresh() {
  S = await api.state();
  if (!widths) {  // once: after this the window itself is what changes them
    widths = {...S.settings.widths};
    Object.entries(widths).forEach(([name, px]) => setWidth(name, px));
    if (!S.settings.skip_welcome) showWelcome();
  }
  document.documentElement.dataset.theme = S.settings.theme || "midnight";
  document.documentElement.dataset.size = S.settings.size || "";
  const mic = S.status.mic === "ok";
  $("#dot").className = "dot" + (S.status.game && mic ? " ok" : "");
  $("#status").textContent = S.status.game ? "VRChat connected" : "VRChat not found";
  $("#listening").textContent = (!S.settings.listening ? "Paused" : mic ? `Listening for “${S.settings.wake}”` : S.status.mic)
    + (S.status.port ? " · " + S.status.port : "");
  $("#phrase").placeholder = S.settings.wake + ", hat on";
  $("#pause").textContent = S.settings.listening ? "Pause" : "Resume";
  if (rivalText !== S.status.rival) {
    rivalText = S.status.rival;
    rivalBar.replaceChildren(...rivalText ? [el("span", {textContent: rivalText}),
      el("button", {textContent: "Listen anyway", title: "Until you close V2OSC", onclick: () => api.listen_anyway().then(refresh)})] : []);
  }
  $("#version").textContent = `v${S.release}`;
  $("#credit").textContent = ` · Rust edition`;
  if ($("#notice")) $("#notice").textContent = S.notice;
  if ($("#sound-problem")) $("#sound-problem").textContent = S.status.sound || "";
  paintLive();
  if (page === "lib") markWorn();
  if (page === "presets" && editing) {
    const worn = !!(S.avatar && S.avatar.id === editing.id);
    document.querySelectorAll(".needs-worn").forEach(b => {
      b.disabled = !worn;
      b.title = worn ? "" : "Wear this avatar to use it";
    });
  }
  if (page === "edit" && editing) { readings = await api.readings(editing.id); paintReadings(); }
  // Redraw only pages that show live data, and only when that data changed,
  // so typing and dragging aren't interrupted.
  // The Audio page changes when you say "stay awake" (or "off"), or Windows changes a default.
  if ((page === "now" && !dragging) || page === "log" || page === "voice") {
    const key = JSON.stringify(page === "voice" ? [page, S.settings.mode, S.defaults, S.status.whisper]
      : [page, S.notice, S.avatar, S.controls, S.presets, S.heard, S.log, S.clashes, S.status.warn, S.settings.wake]);
    if (key !== drawn) { drawn = key; draw(); }
  }
}

$("#nav").append(...PAGES.map(([id, name, icon]) => {
  const button = el("button", {title: name, className: id === page ? "on" : ""});
  button.dataset.p = id;
  button.innerHTML = `<svg viewBox="0 0 24 24">${icon}</svg>`;  // fixed drawings from the list above
  button.append(el("span", {textContent: name}));
  button.onclick = () => show(id);
  return button;
}));
$("#navgrip").replaceWith(grip("nav", $("aside")));
for (const end of ["pointerup", "pointercancel"]) window.addEventListener(end, () => { dragging = false; });
// A focused number box would otherwise change when the wheel passes over it.
document.addEventListener("wheel", e => { if (e.target.type === "number") e.target.blur(); }, {passive: true});
$("#help").onclick = () => openGuide(S ? S.settings.wake : "computer");
$("#version").onclick = () => openGuide(S ? S.settings.wake : "computer", "new");
$("#pause").onclick = () => api.set_setting("listening", !S.settings.listening).then(refresh);
window.addEventListener("backend-ready", async e => {
  api = e.detail.api;
  window.providers = e.detail.providers;
  $("#record").title = window.providers.stt ? "Send up to 8 seconds to " + window.providers.stt : "Record up to 8 seconds for local Vosk";
  $("#message").textContent = window.providers.stt ? "Record sends audio to " + window.providers.stt : "Record uses offline Vosk";
  const tick = async () => { try { await refresh(); } catch (e) { console.error(e); $("#message").textContent = String(e); } setTimeout(tick, 500); };
  tick();
});
