"""Replay the original Python retry tests against the WebView matcher."""
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

root = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(root / "python" / "tests"))
import test_v2osc as legacy

cases = []
match = legacy.secondtry.match


def capture(text, wake, phrases):
    expected = match(text, wake, phrases)
    cases.append([text, wake, sorted(phrases), expected])
    return expected


suite = unittest.TestSuite(legacy.SecondTry("test_" + name) for name in (
    "reads_what_whisper_writes", "never_guesses_between_opposites_or_from_talk",
    "extra_words_never_become_a_command", "small_sizes_stay_small",
    "two_names_that_sound_alike_need_the_exact_one",
))
with patch.object(legacy.secondtry, "match", capture):
    if not unittest.TextTestRunner().run(suite).wasSuccessful() or not cases:
        sys.exit(1)

subprocess.run(["node", "--input-type=module", "-e", """
import {readFileSync} from "node:fs";
import {retriedCommand} from "./web/retry.js";
const cases = JSON.parse(readFileSync(0, "utf8"));
for (const [text, wake, phrases, expected] of cases) {
  const actual = retriedCommand(text, wake, new Set(phrases));
  if (actual !== expected) {
    console.error({text, expected, actual});
    process.exitCode = 1;
  }
}
if (!process.exitCode) console.log(cases.length, "retry decisions matched Python");
"""], cwd=root, input=json.dumps(cases), text=True, check=True)
