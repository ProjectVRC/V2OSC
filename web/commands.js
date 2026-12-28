const units =
  "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen".split(
    " ",
  );
export function words(n) {
  if (n === 100) return "one hundred";
  if (n < 20) return units[n];
  const tens = "x x twenty thirty forty fifty sixty seventy eighty ninety".split(" ");
  return tens[Math.floor(n / 10)] + (n % 10 ? " " + units[n % 10] : "");
}
export function normalize(s) {
  return s
    .toLowerCase()
    .replace(/['’]/g, "")
    .replace(/&/g, " and ")
    .replace(/%/g, " percent ")
    .replace(/\bsize\s+1(0[1-9]|[1-9]\d)\b/g, "size 1.$1")
    .replace(/\bsize\s+(\d?)\.(\d\d?)\b/g, (_, whole, part) => {
      if (!whole || whole === "0" || part.length === 1)
        return "size " + (whole || "0") + " point " + [...part].join(" ");
      return "size " + whole + " " + (part[0] === "0" ? "oh " + part[1] : part);
    })
    .replace(/[^a-z0-9]+/g, " ")
    .trim()
    .replace(/\b\d+\b/g, (n) => (+n <= 100 ? words(+n) : n));
}

export function match(phrase, avatars, live, alias) {
  const text = normalize(phrase);
  if (!text.startsWith("computer ")) throw Error("Start the command with Computer.");
  const cmd = text.slice(9);
  const matches = [];
  for (const a of avatars) {
    const name = normalize(alias(a.id));
    if (name && ["wear " + name, "switch to " + name].includes(cmd))
      matches.push({ id: a.id, index: null, value: null });
    if (a.id !== live.avatar) continue;
    a.controls.forEach(({ name, input }, index) => {
      const key = normalize(name);
      if (!key) return;
      const add = (value) => matches.push({ id: a.id, index, value });
      if (input.type !== "Float") {
        if (cmd === key + " on") add(true);
        if (cmd === key + " off") add(false);
        if (cmd === key && live.values[input.address] != null) add(!live.values[input.address]);
        if (input.type === "Bool") return;
      }
      const float = input.type === "Float";
      if (float && cmd === key + " max") add(1);
      if (float && cmd === key + " off") add(0);
      for (const prefix of [key + " ", key + " to ", "set " + key + " ", "set " + key + " to "]) {
        if (!cmd.startsWith(prefix)) continue;
        let part = cmd.slice(prefix.length);
        if (float) part = part.replace(/ percent$/, "");
        if (part === "half") part = "fifty";
        if (["full", "hundred", "a hundred"].includes(part)) part = "one hundred";
        part = part.replace(/\bto$/, "two");
        for (let n = 0; n <= (float ? 100 : 255); n++) {
          if (part === (n <= 100 ? words(n) : String(n))) add(float ? n / 100 : n);
        }
      }
    });
  }
  if (matches.length !== 1)
    throw Error(
      matches.length ? "Ambiguous command. Nothing sent." : "No matching command for the active avatar.",
    );
  return { ...matches[0], generation: live.generation };
}
