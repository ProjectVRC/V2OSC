import { retriedCommand } from "./retry.js";
import { defaults } from "./names.js";
import { editor, active, shown, saveSetup, changes, clashes, enabledPresets } from "./setup.js";
import { normalize, match, words } from "./commands.js";
import { actions } from "./actions.js";
import { audioEngine } from "./audio.js";
import { voiceClaim, rivalMessage } from "./rivals.js";
import { catalog } from "./catalog.js";
import { exportSetup, readSetup, mergeSetup } from "./portable.js";

const { invoke } = window.__TAURI__.core;
const providers = await invoke("settings");
const data = await (await fetch("game-data.json")).json();
let saved = await invoke("profile", { value: null });
let migrationNotice = "";
if (!Object.keys(saved).length) {
  try {
    const found = await invoke("python_profile", { choose: false });
    if (found) {
      await invoke("import_profile", { value: found, first: true });
      saved = found;
      migrationNotice = "Imported Python settings. Review permissions and audio before resuming.";
    }
  } catch (e) {
    migrationNotice = "Python import failed. " + e;
  }
}
const db = {
  aliases: {},
  menus: {},
  shared: [],
  presets: [],
  setups: {},
  game: data.defaults,
  ...saved,
};
const settings = (db.settings = {
  wake: "computer",
  mode: "each",
  mic: "",
  speaker: "",
  theme: "midnight",
  widths: {},
  wait: 10,
  forever: false,
  stay_commands: true,
  volume: 50,
  whisper: false,
  remote: false,
  feedback: false,
  ...db.settings,
  listening: false,
});
let live = await invoke("status"),
  avatars = [],
  vrcx = {},
  pick = null,
  history = [],
  heard = "",
  notice = migrationNotice,
  said = "",
  expiredAt = 0,
  awake = 0;
if (settings.sttOrigin !== providers.stt) {
  settings.remote = false;
  settings.retryRemote = false;
}
if (settings.ttsOrigin !== providers.tts) settings.feedback = false;
settings.sttOrigin = providers.stt;
settings.ttsOrigin = providers.tts;
const vrcxdOrigin = providers.vrcxd?.origin || "";
settings.use_vrcxd = settings.use_vrcxd === true && settings.vrcxdOrigin === vrcxdOrigin;
settings.vrcxdOrigin = vrcxdOrigin;
const vrcxd = catalog(
  () => invoke("vrcxd_avatars"),
  () => !!vrcxdOrigin && settings.use_vrcxd,
);
const log = [],
  restores = new Map(),
  pending = new Map(),
  recent = new Map();
const empty = { controls: [], presets: [], params: [] };
const avatar = (id) => avatars.find((a) => a.id === id);
let cache = null;
const view = () => {
  if (cache) return cache;
  const result = editor(avatar(live.avatar), db);
  if (!result) return empty;
  result.presets = enabledPresets(result.presets);
  cache = result;
  return cache;
};
const aliases = (id) =>
  (db.aliases[id] ?? localStorage.getItem("alias:" + id) ?? "")
    .split(",")
    .map(normalize)
    .filter(Boolean);
const persist = () => {
  cache = null;
  return invoke("profile", { value: db });
};
function note(result) {
  log.unshift({ result: String(result), said, time: new Date().toLocaleTimeString() });
  log.length = Math.min(100, log.length);
}
function error(e) {
  notice = String(e.message || e);
  note(notice);
  document.querySelector("#message").textContent = notice;
  return notice;
}
function remember(fn) {
  history.unshift(fn);
  history.length = Math.min(20, history.length);
}
const game = actions(data, db, invoke, () => live, remember, note);
let rival = "";
const claim = voiceClaim(invoke, (name, started) => {
  audio.stop();
  settings.listening = false;
  expiredAt = 0;
  awake = 0;
  rival = rivalMessage(name, started);
  note(rival);
});
const audio = audioEngine(
  invoke,
  settings,
  providers,
  vocabulary,
  interpret,
  () => live.generation,
  error,
  claim,
);
const current = (id) => id === live.avatar;
const available = (id) => {
  if (!current(id)) throw Error("Wear this avatar first.");
};
const byId = async () => {
  try {
    avatars = vrcxd.named(await invoke("scan"));
    cache = null;
  } catch (e) {
    error(e);
  }
};
let vrcxRead = 0,
  choosing = false;
async function database() {
  const turn = ++vrcxRead;
  let result = {};
  try {
    result = await invoke("database", { choose: false });
  } catch (e) {
    error(e);
  }
  // A slow read must not bring back what a newer one has replaced.
  if (turn === vrcxRead) vrcx = result;
}
// VRCX's rows cover only the avatars known when it was read, so a new one needs another read.
async function rescan() {
  const known = new Set(avatars.map((a) => a.id));
  await byId();
  if (settings.use_vrcx && avatars.some((a) => !known.has(a.id))) await database();
}
const vrcxText = () => {
  if (vrcx.path) return "VRCX database: " + vrcx.path;
  if (!vrcx.installed)
    return "VRCX wasn't found. If you have it, you can choose its database on the Permissions page.";
  return settings.use_vrcx
    ? "VRCX is on this PC, but its database wasn't found. You can choose it on the Permissions page."
    : "VRCX is on this PC.";
};
await byId();
await database();
let sequence = 0;
async function transmit(id, updates, version = live.generation, tracking = {}) {
  available(id);
  if (!updates.length) throw Error("Nothing to change");
  const before = await invoke("send", { id, updates, generation: version, ...tracking });
  if (live.generation !== version) throw Error("Avatar changed");
  for (const p of updates) live.values[p.address] = p.value;
  return before;
}
async function apply(id, name, steps, extras, auto = false) {
  const version = live.generation;
  available(id);
  const updates = changes(view(), steps, extras);
  const unknown = updates.some((p) => live.values[p.address] == null);
  const token = ++sequence;
  const before = await transmit(
    id,
    updates,
    version,
    auto
      ? {}
      : {
          track: token,
          watched: view()
            .controls.filter((c) => !c.removed)
            .map((c) => c.address),
        },
  );
  if (!auto) {
    for (const saved of restores.values()) for (const p of updates) saved.delete(p.address);
    if (unknown || before.length)
      remember(async () => {
        if (!before.length) {
          throw Error("Previous values unknown");
        }
        await transmit(id, before, version, { undo: token });
      });
  }
  note(name);
  return before;
}
async function wear(id) {
  if (!avatar(id)) throw Error("Unknown avatar");
  await invoke("send", { id, updates: null, generation: live.generation });
  pending.set("wear", { id, until: Date.now() + 6000 });
  note("Wear " + avatar(id).name);
}
async function undo() {
  const fn = history.shift();
  if (!fn) throw Error("Nothing to undo");
  await fn();
  note("Undo");
}
function page() {
  const v = view();
  const taken = new Set(
    [...v.controls.filter(active), ...v.presets].flatMap((c) => [c.name, ...c.also]).map(normalize),
  );
  return game.page(v, taken);
}
async function automatic(key, on) {
  const rule = db.game.auto[key],
    id = live.avatar;
  if (!on && rule.restore) {
    const saved = restores.get(key);
    restores.delete(key);
    const updates = [...(saved?.values() || [])].filter((p) => live.values[p.address] === p.expected);
    if (updates.length) await transmit(id, updates);
    return;
  }
  const name = on ? rule.start : rule.end;
  if (!name) return;
  const found = view().presets.filter((p) => normalize(p.name) === normalize(name));
  if (found.length !== 1) return;
  const before = await apply(id, name, found[0].steps, {}, true);
  if (on && rule.restore) restores.set(key, new Map(before.map((p) => [p.address, p])));
}
async function poll() {
  const prev = live;
  live = await invoke("status");
  if (live.notice) error(live.notice);
  if (live.generation !== prev.generation) {
    cache = null;
    pick = null;
    history = [];
    restores.clear();
    recent.clear();
    game.reset();
    expiredAt = 0;
    awake = 0;
    if (prev.avatar && prev.avatar !== live.avatar) {
      db.previous = prev.avatar;
      if (pending.get("wear")?.id === live.avatar) remember(() => wear(prev.avatar));
      await persist();
    }
    pending.clear();
    await rescan();
  } else {
    for (const [addr, val] of Object.entries(live.values))
      if (prev.values[addr] !== val) {
        const times = (recent.get(addr) || []).filter((t) => Date.now() - t < 5000);
        times.push(Date.now());
        recent.set(addr, times);
        if (pick && !pick.noisy.has(addr) && addr.startsWith("/avatar/parameters/"))
          pick.list = [addr, ...pick.list.filter((p) => p !== addr)];
      }
    for (const [key, state] of data.triggers) {
      const addr = "/avatar/parameters/" + state;
      if (
        prev.values[addr] != null &&
        live.values[addr] != null &&
        !!prev.values[addr] !== !!live.values[addr]
      )
        await automatic(key, !!live.values[addr]).catch(error);
    }
  }
  if (pending.get("wear")?.until < Date.now()) {
    pending.clear();
    error("Avatar change not confirmed by VRChat");
  }
  if (awake > 0 && Date.now() > awake) {
    expiredAt = awake;
    awake = 0;
    audio.chime("asleep");
  }
}
function vocabulary() {
  const v = view();
  const phrases = [
    settings.wake,
    "undo",
    "stop listening",
    "stay awake",
    "stay awake off",
    "switch back",
    "wear",
    "switch to",
    "set",
    "on",
    "off",
    "max",
    "to",
    "percent",
    "size",
    "zoom",
    "meters",
    "point",
    "and a half",
    "half",
    "full",
    "hundred",
    "clear chatbox",
    ...Array.from({ length: 101 }, (_, n) => words(n)),
    ...data.commands.filter((c) => db.game.groups[c[2]]).flatMap((c) => c[3]),
    "say",
    ...(db.game.groups.chat ? db.game.chat.map((r) => r.say || r.text) : []),
    ...avatars.flatMap((a) => aliases(a.id)),
    ...[...v.controls.filter(active), ...v.presets].flatMap((c) => [c.name, ...c.also, c.menu || ""]),
  ];
  return [...new Set(phrases.map(normalize).filter(Boolean))];
}
function resolve(cmd) {
  if (cmd === "undo") return undo;
  if (cmd === "switch back") return () => wear(db.previous);
  const choices = [];
  for (const a of avatars)
    if (aliases(a.id).some((n) => cmd === "wear " + n || cmd === "switch to " + n))
      choices.push(() => wear(a.id));
  const v = view();
  for (const p of v.presets)
    if ([p.name, ...p.also].map(normalize).includes(cmd))
      choices.push(() => apply(v.id, p.name, p.steps));
  for (const c of v.controls.filter(active)) {
    const names = new Set([c.name, ...c.also, c.menu.split("›").at(-1) + " " + c.name].map(normalize));
    for (const name of names) {
      if (!name || !cmd.includes(name)) continue;
      const value = shown(c, live.values[c.address]);
      let result;
      try {
        result = match(
          "computer " + cmd,
          [{ id: v.id, controls: [{ name, input: c }] }],
          { avatar: v.id, values: { [c.address]: value } },
          () => "",
        );
      } catch {
        continue;
      }
      choices.push(() => apply(v.id, cmd, [{ param: c.param, value: result.value }]));
      break;
    }
  }
  if (choices.length > 1) throw Error("Ambiguous command");
  if (choices.length) return choices[0];
  const found = game.lookup(cmd);
  if (found && db.game.groups[found.group]) return () => game.press(cmd, true);
  if (db.game.groups.chat) {
    const row = page().chat.find((r) => !r.problem && "say " + normalize(r.say || r.text) === cmd);
    if (row) return () => game.run("chat", row.text, "Chatbox");
  }
}
function retryCandidates() {
  const v = view();
  const choices = new Set([
    "undo",
    "switch back",
    "stop listening",
    "stay awake",
    "stay awake off",
    "clear chatbox",
  ]);
  for (const [, , group, phrases] of data.commands)
    if (db.game.groups[group]) for (const p of phrases) choices.add(p);
  for (const a of avatars)
    for (const name of aliases(a.id)) {
      choices.add("wear " + name);
      choices.add("switch to " + name);
    }
  for (const c of v.controls.filter(active))
    for (const name of [c.name, ...c.also].map(normalize).filter(Boolean)) {
      if (c.type !== "Float") {
        choices.add(name);
        choices.add(name + " on");
      } else choices.add(name + " max");
      choices.add(name + " off");
    }
  for (const p of v.presets) for (const name of [p.name, ...p.also]) choices.add(normalize(name));
  if (db.game.groups.chat)
    for (const row of db.game.chat) choices.add("say " + normalize(row.say || row.text));
  return choices;
}
async function interpret(text, retry = false, second = false, started = Date.now()) {
  if (second) {
    const rest = retriedCommand(text, settings.wake, retryCandidates(), (cmd) => !!resolve(cmd));
    if (!rest) return;
    text = settings.wake + " " + rest;
  }
  const wake = normalize(settings.wake),
    phrase = normalize(text);
  const woke = phrase === wake || phrase.startsWith(wake + " ");
  if (!woke && (second || started >= (awake || expiredAt))) return;
  const cmd = woke ? phrase.slice(wake.length).trim() : phrase;
  const listen = () => (settings.forever ? Infinity : Date.now() + settings.wait * 1000);
  heard = text;
  if (!cmd) {
    if (settings.mode === "stay") {
      awake = listen();
      audio.chime("heard");
    }
    return;
  }
  const fn = resolve(cmd);
  if (!fn && cmd === "stop listening") {
    expiredAt = 0;
    awake = 0;
    audio.chime("asleep");
    return;
  }
  if (!fn && settings.stay_commands && ["stay awake", "stay awake off"].includes(cmd)) {
    settings.mode = cmd === "stay awake" ? "stay" : "each";
    expiredAt = 0;
    awake = settings.mode === "stay" ? listen() : 0;
    await persist();
    note(cmd);
    return;
  }
  if (cmd === "unk" && retry && woke) return "retry";

  if (!fn && retry && woke) return "retry";
  if (!fn) {
    audio.chime("failed");
    throw Error("No matching command");
  }
  expiredAt = 0;
  awake = settings.mode === "stay" ? listen() : 0;
  said = second ? text + " (second try)" : text;
  try {
    await fn();
    notice = "";
    document.querySelector("#message").textContent = cmd;
    audio.chime("done");
    audio.speak(cmd).catch(error);
    if (!["panic", "safe mode", "clear chatbox", "undo"].includes(cmd) && !cmd.startsWith("say "))
      game.announce(cmd);
  } finally {
    said = "";
  }
}
const safe =
  (fn) =>
  async (...args) => {
    try {
      return await fn(...args);
    } catch (e) {
      return error(e);
    }
  };
const library = () =>
  avatars
    .map((a) => ({
      id: a.id,
      name: a.name,
      voice: aliases(a.id).join(", "),
      uploaded: "",
      updated: "",
      suggestion: normalize(a.name),
      saved: !!db.setups[a.id],
      ...vrcxd.extras(a.id),
      ...vrcx.rows?.[a.id],
    }))
    .sort((a, b) => !!b.voice - !!a.voice);
// Early builds kept voice names outside the profile. Without them an import would hide yours.
const complete = () => {
  const old = Object.keys(localStorage)
    .filter((k) => k.startsWith("alias:"))
    .map((k) => [k.slice(6), localStorage.getItem(k)]);
  return { ...db, aliases: { ...Object.fromEntries(old), ...db.aliases } };
};
// An import may not take these phrases, also not from a group that is switched off right now.
const reserved = (cmd) =>
  !!game.lookup(cmd) ||
  ["undo", "switch back", "stop listening", "stay awake", "stay awake off", "say"].includes(cmd) ||
  cmd.startsWith("say ");
const merge = (file, mode) => mergeSetup(complete(), file, mode, { avatars, reserved });
let nextScan = 0;
const api = {
  importedFrom: db.importedFrom,
  async importPython() {
    const value = await invoke("python_profile", { choose: true });
    if (!value) return;
    if (
      !confirm(
        "Import " +
          Object.keys(value.setups).length +
          " avatar setups and settings from " +
          value.importedFrom +
          "? This replaces the Rust profile after saving a backup. Unsaved edits will be lost.",
      )
    )
      return;
    audio.stop();
    await invoke("import_profile", { value, first: false });
    location.reload();
  },
  // Everything, or only what one avatar uses. "" when the dialog was cancelled.
  async export_setup(id) {
    if (id && !avatar(id)) throw Error("That avatar's file can't be read. Switch to it in VRChat first.");
    const { file, left } = exportSetup(complete(), id ? avatar(id) : null);
    const path = await invoke("portable_export", { text: JSON.stringify(file, null, 2) });
    if (!path) return "";
    return `Saved ${path}` + (left ? `. Left out ${left} that can't be shared` : "");
  },
  // Null when the dialog was cancelled. Nothing changes until apply_setup.
  async read_setup() {
    const text = await invoke("portable_import");
    if (text == null) return null;
    const file = readSetup(text);
    return { file, summary: merge(file, "keep").summary };
  },
  // The page has to reload afterwards, as it still shows the old setup.
  async apply_setup(file, mode) {
    const keys = ["aliases", "menus", "renames", "shared", "presets", "setups"];
    const pick = (from) => Object.fromEntries(keys.map((k) => [k, from[k]]));
    const old = pick(db);
    const { db: merged, summary } = merge(file, mode);
    if (!summary.changed) return { summary, backup: null, paused: false };
    Object.assign(db, pick(merged));
    cache = null;
    try {
      const backup = await invoke("portable_apply", { value: db });
      const paused = settings.listening;
      audio.stop();
      settings.listening = false;
      expiredAt = 0;
      awake = 0;
      return { summary, backup, paused };
    } catch (e) {
      Object.assign(db, old);
      cache = null;
      throw e;
    }
  },
  async state() {
    await poll();
    if (live.avatar && !avatar(live.avatar) && Date.now() > nextScan) {
      nextScan = Date.now() + 5000;
      await rescan();
    }
    const a = avatar(live.avatar),
      v = view();
    return {
      release: "0.4.0",
      avatar: live.avatar ? { id: live.avatar, name: a?.name || live.avatar, loaded: !!a } : null,
      controls: v.controls
        .filter(active)
        .map((c) => ({ ...c, value: shown(c, live.values[c.address]) })),
      presets: v.presets.filter((p) => p.steps.length),
      settings: { ...settings },
      heard,
      notice,
      log,
      clashes: clashes(v),
      live: game.live(),
      status: { game: !!live.avatar, port: live.error, rival, warn: [],...audio.status() },
      defaults: [audio.system("audioinput"), audio.system("audiooutput")],
    };
  },
  async avatars() {
    await byId();
    await database();
    return library();
  },
  // The list again once VRCXD has something new, else null. Nothing waits for this.
  async vrcxd_refresh() {
    if (!(await vrcxd.refresh())) return null;
    avatars = vrcxd.named(avatars);
    cache = null;
    return library();
  },
  vrcxd_status: () => ({ origin: "", problem: "", ...providers.vrcxd, note: vrcxd.note(avatars) }),
  picture: async (id) =>
    settings.use_vrcx ? invoke("thumbnail", { id, url: vrcx.rows?.[id]?.url || "" }) : null,
  vrcx_status: async () => ({ ...vrcx, chosen: !!settings.vrcx_path, text: vrcxText() }),
  // "" when saved, null when nothing was chosen, otherwise why the old choice was kept.
  async choose_vrcx(forget) {
    if (choosing) return null;
    choosing = true;
    const old = settings.vrcx_path;
    try {
      const path = forget ? "" : await invoke("database", { choose: true });
      if (path == null) return null;
      settings.vrcx_path = path;
      await persist();
    } catch (e) {
      settings.vrcx_path = old;
      return String(e.message || e);
    } finally {
      choosing = false;
    }
    await database();
    return "";
  },
  editor: async (id) => editor(avatar(id), db),
  defaults: async (id) => defaults(avatar(id), db.menus),
  async save(id, controls, presets, acts) {
    const old = structuredClone(db);
    cache = null;
    try {
      saveSetup(db, avatar(id), controls, presets, acts);
      await persist();
    } catch (e) {
      Object.assign(db, {
        renames: old.renames,
        setups: old.setups,
        shared: old.shared,
        presets: old.presets,
      });
      throw e;
    }
    return { ok: true, warning: "", editor: editor(avatar(id), db) };
  },
  async rename_menu(originals, newName) {
    newName = newName.trim().replace(/\s+/g, " ").slice(0, 40);
    if (newName === "Other" || originals.includes("Other"))
      return { name: originals[0], warning: "This menu cannot be renamed." };
    if (originals.includes(newName)) newName = "";
    for (const key of originals) db.menus[key] = newName;
    await persist();
    return { name: newName.trim() || originals[0], warning: "" };
  },
  async apply_preset(id, name, steps, extras) {
    try {
      await apply(id, name, steps, extras);
      return { ok: true, message: "Sent" };
    } catch (e) {
      return { ok: false, message: error(e) };
    }
  },
  current_values: async (id) =>
    current(id)
      ? Object.fromEntries(
          view()
            .controls.filter((c) => live.values[c.address] != null)
            .map((c) => [c.param, shown(c, live.values[c.address])]),
        )
      : null,
  readings: async (id) => (current(id) ? live.values : null),
  async pick_start(id, known) {
    if (!current(id)) return "Wear this avatar first";
    if (known.some((k) => !avatar(id)?.params.some((p) => p.address === k)))
      return "Reopen this avatar after its update.";
    pick = {
      list: [],
      noisy: new Set(
        [...recent]
          .filter(([, t]) => t.filter((n) => Date.now() - n < 5000).length >= 3)
          .map(([a]) => a),
      ),
    };
    return "";
  },
  pick_read: async (id) => (current(id) ? (pick?.list ?? null) : null),
  pick_stop: async () => {
    pick = null;
  },
  press: safe((id, param, value) => apply(id, param, [{ param, value }])),
  try_param: safe(async (id, param, extra) => {
    available(id);
    const params = avatar(id).params,
      first = params.find((p) => p.param === param);
    const value =
      first.type === "Bool" ? !live.values[first.address] : Number(!live.values[first.address]);
    const version = live.generation;
    const before = await transmit(
      id,
      params
        .filter((p) => p.type === first.type && [param, ...extra].includes(p.param))
        .map((p) => ({ ...p, value })),
    );
    remember(() => transmit(id, before, version));
    return "Sent";
  }),
  wear: safe(wear),
  async set_voice_name(id, text) {
    db.aliases[id] = text;
    await persist();
    return avatars.some((a) => a.id !== id && aliases(a.id).some((n) => aliases(id).includes(n)))
      ? "Duplicate voice name"
      : "";
  },
  microphones: async () => audio.names("audioinput"),
  speakers: async () => audio.names("audiooutput"),
  default_microphone: async () => audio.system("audioinput"),
  default_speaker: async () => audio.system("audiooutput"),
  play_sound: async (name) => audio.chime(name, true),
  game_page: async () => page(),
  game_press: safe((phrase) => game.press(phrase)),
  game_number: safe((kind, n) => game.run(kind, n, "Zoom " + n)),
  async save_height(n) {
    db.game.height = n == null ? null : Math.min(100, Math.max(0.1, n));
    await persist();
    return n ? "Default saved" : "Default forgotten";
  },
  async set_announce(on, nickname, hide) {
    db.game.announce = { on, nickname, hide };
    await persist();
  },
  send_chat: safe((text) => game.run("chat", text, "Chatbox")),
  async set_group(key, on) {
    db.game.groups[key] = on;
    await persist();
  },
  async save_chat(rows, sound) {
    db.game.chat = rows;
    db.game.sound = sound;
    await persist();
    return page().chat;
  },
  async set_auto(key, start, end, restore) {
    db.game.auto[key] = { start, end, restore };
    restores.delete(key);
    await persist();
  },
  async clear_log() {
    log.length = 0;
  },
  async listen_anyway() {
    claim.insist();
    return api.set_setting("listening", true);
  },
  async set_setting(key, value) {
    if (key === "wake" && !normalize(value)) return false;
    if (settings[key] === value) return true;
    settings[key] = value;
    if (key === "listening") rival = "";
    if (key === "mic"|| key === "speaker") notice = "";
    if (
      ["wake", "mode", "mic", "listening", "remote", "retryRemote", "whisper", "forever"].includes(key)
    ) {
      expiredAt = 0;
      awake = 0;
      audio.stop();
    }
    await persist();
    if (
      ["wake", "mode", "mic", "listening", "remote", "retryRemote", "whisper", "forever"].includes(key)
    )
      await audio.start();
    if (key === "use_vrcx") await database();
    // Switching VRCXD off takes its names away again.
    if (key === "fix_files" || key === "use_vrcxd") await byId();
    return true;
  },
};
document.querySelector("#typed").onsubmit = (e) => {
  e.preventDefault();
  const input = document.querySelector("#phrase");
  if (!normalize(input.value).startsWith(normalize(settings.wake) + " ") && Date.now() >= awake)
    error("Start with " + settings.wake);
  else interpret(input.value).catch(error);
};
document.querySelector("#record").onclick = audio.record;
document.querySelector("#undo").onclick = safe(undo);
window.dispatchEvent(new CustomEvent("backend-ready", { detail: { api, providers } }));
