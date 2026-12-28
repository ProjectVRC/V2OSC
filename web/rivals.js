// Only one program should take voice commands, or a toggle flips twice. This holds the claim of
// docs/voice-owner.md while continuous listening is on, and watches for programs that ignore it.
export function voiceClaim(invoke, onRival, every = 4000) {
  let turn = 0,
    asked = false,
    anyway = false,
    timer,
    queue = Promise.resolve();
  // One call at a time, in order: a release sent after a claim must also arrive after it.
  // A failed call counts as no rival, so a broken check never takes the voice commands away.
  const ask = (listening) =>
    (queue = queue
      .then(() => invoke("rivals", { listening, anyway }))
      .then((r) => r?.rival || "")
      .catch(() => ""));
  // The page may have been reloaded while it listened.
  ask(false);
  async function check(started) {
    const mine = turn;
    const rival = await ask(true);
    if (mine !== turn) return false;
    if (rival) {
      // The claim was given up with this answer.
      asked = false;
      turn++;
      onRival(rival, started);
      return false;
    }
    timer = setTimeout(check, every, true);
    return true;
  }
  return {
    // Whether listening may start. False too when it was released while waiting.
    take() {
      clearTimeout(timer);
      turn++;
      asked = true;
      return check(false);
    },
    release() {
      clearTimeout(timer);
      turn++;
      if (asked) ask(false);
      asked = false;
    },
    // For this session only: never kept in the settings.
    insist() {
      anyway = true;
    },
  };
}
export const rivalMessage = (rival, started) =>
  (started
    ? `Paused. ${rival} started taking voice commands`
    : `Not listening. ${rival} is already taking voice commands`) +
  ", so each command would run twice. Turn off voice there, then press Resume.";
