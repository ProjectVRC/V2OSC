import { normalize, words } from "./commands.js";
const numbers = new Set([
  ...Array.from({ length: 101 }, (_, n) => words(n)).flatMap((s) => s.split(" ")),
  "half",
  "full",
  "point",
  "oh",
]);
function likeness(a, b) {
  if (a === b) return 1;
  if (!a || !b || a.length > 256 || b.length > 256) return 0;
  // Match contiguous blocks recursively, with the earliest match winning ties
  // as in Python's SequenceMatcher for short strings without junk characters.
  function matches(lo, hi, start, end) {
    let count = 0,
      at = lo,
      from = start;
    for (let i = lo; i < hi; i++)
      for (let j = start; j < end; j++) {
        let n = 0;
        while (i + n < hi && j + n < end && a[i + n] === b[j + n]) n++;
        if (n > count) {
          at = i;
          from = j;
          count = n;
        }
      }
    return count ? count + matches(lo, at, start, from) + matches(at + count, hi, from + count, end) : 0;
  }
  return (2 * matches(0, a.length, 0, b.length)) / (a.length + b.length);
}
function plain(tokens) {
  const parts = tokens.slice();
  if (parts[0] === "set") parts.shift();
  if (parts.at(-1) === "percent") parts.pop();
  return parts.filter((w, i) => w !== "to" || i === parts.length - 1);
}
// Only used after Vosk has independently recognized the configured wake word.
export function retriedCommand(text, wake, candidates, exact = () => false) {
  const tokens = normalize(text).split(" "),
    start = normalize(wake).split(" ");
  let best = 0,
    cut = 0;
  for (const count of [start.length, start.length + 1, start.length - 1]) {
    if (count < 1 || count >= tokens.length) continue;
    const heard = tokens.slice(0, count).join(""),
      wanted = start.join("");
    const score = likeness(heard, wanted);
    if (
      score > best &&
      (count === start.length ? score >= 0.7 : score >= 0.8 && heard.slice(0, 2) === wanted.slice(0, 2))
    ) {
      best = score;
      cut = count;
    }
  }
  if (!cut) return "";
  const cmd = tokens.slice(cut).join(" ");
  if (candidates.has(cmd) || exact(cmd)) return cmd;
  const rest = plain(tokens.slice(cut));
  const groups = new Map();
  for (const phrase of [...candidates].sort()) {
    const target = plain(phrase.split(" "));
    const key = target.join("");
    if (!groups.has(key)) groups.set(key, new Map());
    const variants = groups.get(key);
    if (!variants.has(target.join(" "))) variants.set(target.join(" "), phrase);
  }
  const same = groups.get(rest.join(""));
  if (same) return same.get(rest.join(" ")) ?? (same.size === 1 ? [...same.values()][0] : "");
  const similar = [];
  for (const variants of groups.values())
    for (const [name, phrase] of variants) {
      const target = name.split(" ");
      if (target.length !== rest.length) continue;
      if (
        target.some((word, i) => {
          const actual = rest[i];
          if (word === actual) return false;
          if (
            numbers.has(word) ||
            numbers.has(actual) ||
            ["on", "off", "max"].includes(word) ||
            ["on", "off", "max"].includes(actual)
          )
            return true;
          return word.startsWith("un") !== actual.startsWith("un") || likeness(actual, word) < 0.7;
        })
      )
        continue;
      const score = likeness(rest.join(""), target.join(""));
      if (score >= 0.86) similar.push({ score, phrase: variants.size === 1 ? phrase : "" });
    }
  similar.sort((a, b) => b.score - a.score);
  if (similar.length > 1 && similar[0].score - similar[1].score < 0.04) return "";
  return similar[0]?.phrase || "";
}
