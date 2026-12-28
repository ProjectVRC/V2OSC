import { normalize, words } from "./commands.js";
export function actions(data, db, invoke, current, remember, log) {
  const g = db.game;
  const value = (k) => current().values[k];
  const trigger = (k) => "/avatar/parameters/" + k;
  const live = () => ({
    states: Object.fromEntries(
      data.triggers
        .filter(([, s]) => value(trigger(s)) != null)
        .map(([, s]) => [s, !!value(trigger(s))]),
    ),
    height: value("/avatar/eyeheight") || null,
    scaling: value("/avatar/eyeheightscalingallowed") !== false,
  });
  const zoom = "/usercamera/Zoom",
    height = "/avatar/eyeheight",
    mute = "/input/Voice",
    chat = "/chatbox/input";
  let normal,
    lastChat = 0,
    lastAnnouncement = 0,
    announcement;
  const send = (addr, value, sound = false) =>
    invoke("game", { addr, value, sound, generation: current().generation });
  async function run(action, arg, title) {
    let addr,
      v = arg,
      old,
      sound = false;
    switch (action) {
      case "photo":
        addr = "/usercamera/Capture";
        break;
      case "timed":
        addr = "/usercamera/CaptureDelayed";
        break;
      case "close":
        addr = "/usercamera/Mode";
        v = 0;
        break;
      case "button":
        addr = data.buttons[arg][0];
        break;
      case "switch":
        addr = "/usercamera/" + arg[0];
        v = arg[1];
        old = value(addr);
        break;
      case "zoom_by":
      case "zoom":
        addr = zoom;
        old = value(addr);
        v = Math.max(20, Math.min(150, action === "zoom" ? arg : (old ?? 45) + arg));
        break;
      case "grow":
      case "normal":
      case "size":
        addr = height;
        old = live().height;
        normal ??= old;
        v =
          action === "grow"
            ? old
              ? old * arg
              : null
            : action === "normal"
              ? (g.height ?? normal)
              : arg;
        if (!v) throw Error("Height unknown. Save a default first.");
        v = Math.min(100, Math.max(0.1, v));
        break;
      case "mute":
        addr = mute;
        old = live().states.MuteSelf;
        if (old === arg) throw Error(arg ? "Already muted" : "Already unmuted");
        break;
      case "chat":
      case "clear":
        addr = chat;
        v = action === "clear" ? "" : arg;
        old = action === "chat" ? "" : null;
        sound = !!v && g.sound;
        clearTimeout(announcement);
        lastChat = Date.now();
        break;
      default:
        throw Error("Unknown action");
    }
    await send(addr, v, sound);
    remember(async () => {
      if (old == null) throw Error("Cannot undo " + title);
      await send(addr, old);
    });
    log(title);
    return title;
  }
  function announce(result) {
    clearTimeout(announcement);
    if (!g.announce.on || Date.now() - lastChat < 10000) return;
    const line =
      "🤖 " +
      (g.announce.nickname || db.settings.wake) +
      " >> " +
      (g.announce.hide ? "Consider it done." : result);
    announcement = setTimeout(
      () => {
        if (g.announce.on) {
          lastAnnouncement = Date.now();
          send(chat, line).catch(log);
        }
      },
      Math.max(0, lastAnnouncement + 3000 - Date.now()),
    );
  }
  const commands = new Map();
  for (const [action, arg, group, phrases] of data.commands) {
    for (const phrase of phrases) commands.set(phrase, { action, arg, group });
  }
  commands.set("clear chatbox", { action: "clear", arg: null, group: "chat" });
  for (let n = 20; n <= 100; n++)
    commands.set("zoom " + words(n), { action: "zoom", arg: n, group: "camera" });
  const heights = new Map([["half a", 0.5]]);
  for (let n = 1; n <= 100; n++) heights.set(words(n), n);
  for (let n = 0; n <= 9; n++) {
    if (n) heights.set(words(n) + " and a half", n + 0.5);
    for (let k = 1; k < 100; k++) {
      const digit = words(Math.floor(k / 10)) + (k % 10 ? " " + words(k % 10) : "");
      heights.set(words(n) + " point " + digit, n + k / 100);
      if (!n) heights.set("point " + digit, k / 100);
      if (n) heights.set(words(n) + " " + (k < 10 ? "oh " : "") + words(k), n + k / 100);
    }
  }
  function lookup(phrase) {
    if (phrase.startsWith("size ")) {
      const arg = heights.get(phrase.slice(5).replace(/ meters?$/, ""));
      if (arg) return { action: "size", arg, group: "size" };
    }
    return commands.get(phrase);
  }
  async function press(phrase, voice = false) {
    const cmd = lookup(phrase);
    if (!cmd || (voice && !g.groups[cmd.group])) throw Error("No matching command");
    return run(cmd.action, cmd.arg, phrase);
  }
  function page(view, taken) {
    const chat = g.chat.map((row) => {
      const say = "say " + normalize(row.say || row.text);
      const problem =
        !say || !row.text
          ? "Enter both a phrase and message"
          : taken.has(say) || lookup(say)
            ? "Phrase already in use"
            : g.chat.filter((r) => "say " + normalize(r.say || r.text) === say).length > 1
              ? "Duplicate phrase"
              : "";
      return { ...row, problem };
    });
    return structuredClone({
      groups: data.groups.map(([key, title]) => ({
        key,
        title,
        on: g.groups[key],
        commands: data.commands
          .filter((c) => c[2] === key)
          .map((c) => ({ say: c[3][0], taken: taken.has(c[3][0]) })),
      })),
      chat,
      sound: g.sound,
      height: g.height,
      announce: { ...g.announce, icon: "🤖", hidden_line: "Consider it done." },
      auto: data.triggers.map(([key, state, starts, ends]) => ({
        key,
        state,
        starts,
        ends,
        ...g.auto[key],
      })),
      live: live(),
      wearing: !!current().avatar,
      here: view.presets.map((p) => p.name),
      presets: [
        ...new Set(
          [...db.presets, ...Object.values(db.setups).flatMap((a) => a.presets)].map((p) => p.name),
        ),
      ],
    });
  }
  return {
    live,
    page,
    press,
    run,
    lookup,
    announce,
    reset() {
      normal = null;
      clearTimeout(announcement);
    },
  };
}
