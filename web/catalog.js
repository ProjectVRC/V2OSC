// What an optional VRCXD server knows about your avatars. It only adds to the avatars in
// VRChat's own OSC files: V2OSC can't control one that isn't there.
const nameless = (name) => !name?.trim() || name.trim() === "Unnamed";
const date = (text) => {
  const at = new Date(text || NaN);
  return isNaN(at) ? "" : at.toISOString();
};
// `allowed` is asked each time, so switching the permission off hides everything at once.
export function catalog(read, allowed, now = Date.now) {
  let rows = new Map(),
    asked = -Infinity,
    running = null,
    problem = "";
  const get = (id) => (allowed() ? rows.get(id) : undefined);
  async function load() {
    try {
      const reply = await read();
      if (!allowed()) return false;
      rows = new Map(reply.avatars.map((a) => [a.id, a]));
      problem = "";
      return true;
    } catch (e) {
      problem = String(e.message || e);
      return false;
    } finally {
      // An answer cut off by the switch doesn't count, so switching it on again asks again.
      if (!allowed()) {
        asked = -Infinity;
        problem = "";
      }
      running = null;
    }
  }
  return {
    // True when there is something new. Asks at most once a minute and never throws.
    refresh() {
      if (!allowed()) return Promise.resolve(false);
      if (running) return running;
      if (now() - asked < 60000) return Promise.resolve(false);
      asked = now();
      return (running = load());
    },
    named: (avatars) =>
      avatars.map((a) => (nameless(a.name) && get(a.id)?.name ? { ...a, name: get(a.id).name } : a)),
    extras(id) {
      const a = get(id);
      return {
        author: a?.author || "",
        lastWorn: date(a?.lastWorn),
        own: !!a?.own,
        favorite: !!a?.sources.some((s) => s === "favorite" || s === "local_favorite"),
      };
    },
    note(avatars) {
      if (!allowed()) return "";
      if (running) return "Reading avatars…";
      if (problem) return problem;
      if (asked === -Infinity) return "Reads when you open Avatars.";
      const here = avatars.filter((a) => rows.has(a.id)).length;
      return `Read ${rows.size} avatars. ${here} of them have VRChat OSC files on this PC and show in Avatars.`;
    },
  };
}
