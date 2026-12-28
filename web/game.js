"use strict";
/* The VRChat, Chatbox and Automatic pages. Uses the small pieces in app.js. */

const RESTORE = "\u0001restore";  // the "put things back" choice, which no preset can be called

const GROUP_NOTES = {
  camera: "Open the camera in VRChat first: apps aren't allowed to. You can also say “zoom fifty” (20 to 100) or “zoom max”. Undo puts a setting back.",
  size: "Say “size one and a half meters”. It's your eye height. Some worlds don't allow changing it.",
  mute: "Needs Toggle Voice on in VRChat. When you're unmuted, others hear you say the command.",
  safe: "Turns on VRChat's Safe Mode, which hides other people's avatars and effects. Turn it off from VRChat's menu.",
  moves: "Off until you switch it on. Turning works in VR with Comfort Turning on.",
};

const card = (...kids) => el("div", {className: "card"}, ...kids.filter(Boolean));
const setting = (name, control, note) => el("div", {className: "set"},
  el("div", {className: "grow"}, el("div", {textContent: name}),
    note ? el("div", {className: "muted", textContent: note}) : null), control);
const setGroup = (key, on) => api.set_group(key, on).then(refresh).catch(() => {
  alert("Couldn't save that, so nothing has changed.");
  draw();
});
const live = key => {
  const line = el("div", {className: "muted live"});
  line.dataset.live = key;
  return line;
};

// What VRChat last reported, updated in place so nothing you're using is redrawn.
function paintLive() {
  if (!S) return;
  const {states, height, scaling} = S.live;
  const known = (key, yes, no) => key in states ? (states[key] ? yes : no) : "unknown";
  const text = {
    height: !scaling ? "This world doesn't allow changing your size."
      : height ? `You're at ${Math.round(height * 100) / 100} m.` : "VRChat hasn't said how tall you are yet.",
    mute: `VRChat says: ${known("MuteSelf", "muted", "unmuted")}.`,
    afk: `VRChat says: ${known("AFK", "AFK", "not AFK")}.`,
    sit: `VRChat says: ${known("Seated", "sitting", "not sitting")}.`,
  };
  document.querySelectorAll("#page [data-live]").forEach(line => { line.textContent = text[line.dataset.live]; });
}

/* ---------- VRChat ---------- */
async function gamePage() {
  const data = await api.game_page();
  const note = el("div", {className: "warn", id: "gamenote"});
  const report = async sent => {
    const message = await sent;
    note.textContent = message || "";
    await refresh();
  };
  // A box for any number. An empty one does nothing, unless it means "none".
  const number = (send, label, props, emptyToo) => {
    const box = el("input", {type: "number", ariaLabel: label, ...props});
    const go = () => {
      if (!box.validity.badInput && (box.value !== "" || emptyToo)) report(send(box.value === "" ? null : Number(box.value)));
    };
    box.onkeydown = e => { if (e.key === "Enter") go(); };
    return el("div", {className: "number"}, box, el("button", {textContent: label, onclick: go}));
  };
  const extra = {
    camera: () => number(n => api.game_number("zoom", n), "Set zoom", {min: 20, max: 150, placeholder: "20 to 150"}),
    size: () => el("div", {className: "default-height"},
      el("b", {textContent: "Default height"}),
      el("div", {className: "muted", textContent: "“Reset size” brings you back to this. Leave it empty to go back to the height you had before."}),
      number(api.save_height, "Save default", {id: "height", min: 0.1, max: 100, step: 0.01,
        placeholder: "meters, e.g. 1.65", title: "Default height in meters", value: data.height ?? ""}, true)),
  };
  const group = g => card(
    el("div", {className: "set"}, el("b", {textContent: g.title}),
      el("label", {className: "voice"}, muted("Voice"),
        switcher(g.on, on => setGroup(g.key, on), `Voice commands for ${g.title}`))),
    el("div", {className: "muted", textContent: GROUP_NOTES[g.key]}),
    g.key === "size" || g.key === "mute" ? live(g.key === "size" ? "height" : "mute") : null,
    el("div", {className: "chips"}, ...g.commands.map(c => el("button", {
      textContent: c.say, className: c.taken ? "taken" : "",
      title: c.taken ? "One of your toggles or presets already uses these words, so saying them does that instead" : "",
      onclick: () => report(api.game_press(c.say))}))),
    extra[g.key]?.());
  return [
    pageHead(null, "VRChat", `Say “${S.settings.wake}, …” with any of these, or click. Switch Voice off for what you don't want heard.`),
    note,
    el("div", {className: "columns"}, ...data.groups.filter(g => g.key !== "chat").map(group))];
}

/* ---------- chatbox ---------- */
// Saves go one at a time and in order, so an older copy can't land on top of a newer one.
let chatSaving = Promise.resolve(), chatPending = null, chatDraft = null;
function flushChat() {
  chatPending?.();
  return chatSaving;
}

async function chatPage() {
  await flushChat();
  const data = await api.game_page();
  const chat = data.groups.find(g => g.key === "chat");
  // A draft is kept only when saving it failed.
  const rows = (chatDraft?.rows || data.chat).map(row => ({say: row.say, text: row.text, problem: row.problem}));
  let sound = chatDraft ? chatDraft.sound : data.sound;
  const note = el("div", {className: "warn", id: "gamenote",
    textContent: chatDraft ? "Not saved yet. Trying again…" : ""});
  const status = muted("");
  const list = el("div");
  const filled = () => rows.filter(row => row.say.trim() || row.text.trim());
  const showProblems = () => rows.forEach(row => { if (row.line) row.line.textContent = row.problem || ""; });
  let timer, edits = 0;  // "Saved" is only true if nothing changed since that copy was sent
  const write = () => {
    clearTimeout(timer);
    chatPending = null;
    chatSaving = chatSaving.then(async () => {
      const sending = edits;
      const sent = filled();
      const saved = await api.save_chat(sent.map(({say, text}) => ({say, text})), sound);
      chatDraft = null;
      rows.forEach(row => { row.problem = saved[sent.indexOf(row)]?.problem || ""; });
      showProblems();
      note.textContent = "";
      status.textContent = sending === edits ? "Saved ✓" : "";
    }).catch(error => {
      chatDraft = {rows, sound};
      status.textContent = "";
      note.textContent = `Couldn't save: ${error.message || error}. Your messages are still here.`;
    });
  };
  // While you type: shortly after you stop, so closing the app loses next to nothing.
  const soon = () => {
    edits++;
    clearTimeout(timer);
    status.textContent = "";
    chatPending = write;
    timer = setTimeout(write, 400);
  };
  const render = () => {
    list.replaceChildren(...rows.map(row => {
      row.line = el("div", {className: "warn", textContent: row.problem || ""});
      const full = el("div", {className: "warn"});  // its own line, so saving doesn't wipe it
      return el("div", {className: "message"},
        el("input", {value: row.say, maxLength: 60, placeholder: "what you say (optional)", ariaLabel: "What you say",
          oninput: e => { row.say = e.target.value; soon(); }, onchange: () => chatPending?.()}),
        el("textarea", {value: row.text, maxLength: 144, rows: 2, placeholder: "what appears in the chatbox",
          ariaLabel: "What appears in the chatbox", onchange: () => chatPending?.(), oninput: e => {
            const box = e.target;
            if (box.value.split("\n").length > 9) {  // refuse it, rather than lose what was at the end
              const at = Math.max(0, box.selectionStart - (box.value.length - row.text.length));
              box.value = row.text;
              box.setSelectionRange(at, at);
              full.textContent = "VRChat's chatbox holds 9 lines, so that didn't fit.";
              return;
            }
            full.textContent = "";
            row.text = box.value;
            soon();
          }}),
        el("div", {className: "actions"},
          el("button", {textContent: "Send", onclick: async () => {
            note.textContent = await api.send_chat(row.text);
          }}),
          el("button", {textContent: "✕", title: "Delete", onclick: () => {
            if (row.text && !confirm(`Delete the message “${row.text}”?`)) return;
            rows.splice(rows.indexOf(row), 1);
            render();
            write();
          }})),
        full, row.line);
    }), rows.length ? "" : el("p", {className: "muted", textContent: "No messages yet."}));
  };
  render();
  if (chatDraft) soon();  // the last save failed
  const wake = S.settings.wake;
  const told = {...data.announce};
  const preview = el("div", {className: "bubble"});
  const paintPreview = () => {
    const name = told.nickname.trim() || wake[0].toUpperCase() + wake.slice(1);
    preview.textContent = `${told.icon} ${name} >> ${told.hide ? told.hidden_line : "Glasses on"}`;
  };
  const keepTold = change => {
    Object.assign(told, change);
    paintPreview();
    return api.set_announce(told.on, told.nickname, told.hide)
      .catch(() => { note.textContent = "Couldn't save that. Try again."; });
  };
  paintPreview();
  const announce = el("div", {className: "card narrow", id: "announce"},
    setting("Announce commands", switcher(told.on, on => keepTold({on}), "Announce commands"),
      "When a voice command works, the chatbox says what V2OSC did. People near you can see it, including the names of your toggles."),
    setting("Nickname", el("input", {id: "nickname", value: told.nickname, maxLength: 30, placeholder: "nickname",
      ariaLabel: "Nickname", oninput: e => { told.nickname = e.target.value; paintPreview(); },
      onchange: e => keepTold({nickname: e.target.value})}), "Who did it. Empty uses your wake word."),
    setting("Hide names", switcher(told.hide, hide => keepTold({hide}), "Hide names"),
      "Doesn't say which toggle, preset or avatar it was."),
    setting("Looks like", preview));
  return [
    pageHead(null, "Chatbox", `Save messages, then say “${wake}, say …”. People near you can see them.`, status),
    note,
    el("div", {className: "card narrow"},
      setting("Voice commands", switcher(chat.on, on => setGroup("chat", on), "Voice commands for the chatbox")),
      setting("Notification sound", switcher(sound, on => { sound = on; write(); }, "Notification sound"),
        "The ping others hear when a message appears")),
    el("div", {className: "card narrow"}, list,
      el("div", {className: "buttons"},
        el("button", {textContent: "+ Add message", onclick: () => {
          rows.push({say: "", text: ""});
          render();
          list.querySelectorAll("textarea")[rows.length - 1].focus();
        }}),
        el("button", {textContent: "Clear chatbox",
          onclick: async () => { note.textContent = await api.game_press("clear chatbox"); }}))),
    el("p", {className: "muted narrow", textContent: "Leave “what you say” empty to say the message itself. “Clear chatbox” removes what's showing."}),
    el("h2", {className: "part-head narrow", textContent: "Announcements"}),
    announce];
}

/* ---------- automatic presets ---------- */
async function autoPage() {
  const data = await api.game_page();
  const here = data.here.map(name => name.toLowerCase());
  const rule = r => {
    const missing = el("div", {className: "warn"});
    const check = () => {
      const chosen = [...new Set([r.start, r.end].filter(Boolean))];
      const count = name => here.filter(other => other === name.toLowerCase()).length;
      const lost = chosen.filter(name => !count(name));
      const twice = chosen.filter(name => count(name) > 1);
      missing.textContent = !data.wearing ? ""
        : twice.length ? `This avatar has two presets called ${twice.join(", ")}, so neither runs. Rename one.`
        : lost.length ? `The avatar you're wearing doesn't have: ${lost.join(", ")}` : "";
    };
    const keep = () => {
      check();
      api.set_auto(r.key, r.start, r.end, r.restore)
        .catch(() => { missing.textContent = "Couldn't save that. Try again."; });
    };
    const choose = (current, first, onchange) => {
      const list = [...first, ...data.presets.map(name => [name, name])];
      if (!list.some(([value]) => value === current)) list.push([current, `${current} (deleted)`]);
      return el("select", {onchange: e => { onchange(e.target.value); keep(); }}, ...options(list, current));
    };
    check();
    return card(
      setting(r.starts, choose(r.start, [["", "Nothing"]], value => { r.start = value; })),
      setting(r.ends, choose(r.restore ? RESTORE : r.end, [["", "Nothing"], [RESTORE, "Put things back"]], value => {
        r.restore = value === RESTORE;
        r.end = r.restore ? "" : value;
      })),
      live(r.key), missing);
  };
  return [
    pageHead(null, "Automatic", "Run a preset by itself when you go AFK, sit down or mute."),
    data.presets.length ? null : el("p", {className: "warn", textContent: "Make a preset on the Presets page first."}),
    el("div", {className: "narrow"}, ...data.auto.map(rule)),
    el("p", {className: "muted narrow", textContent: "A preset runs only if the avatar you're wearing has it. “Put things back” restores what the first preset changed, unless you've changed it since. Pause only stops listening, not these."})
  ].filter(Boolean);
}
