import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { retriedCommand } from "../web/retry.js";
// What the Python app's matcher decided for its own test sentences, saved when that app was removed.
const { phrases, cases } = JSON.parse(readFileSync(new URL("retry-cases.json", import.meta.url)));
test("second tries decide as the Python app did", () => {
  assert.equal(cases.length, 48);
  for (const [text, wake, set, expected] of cases)
    assert.equal(retriedCommand(text, wake, new Set(phrases[set])), expected, text);
});
