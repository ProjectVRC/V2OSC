import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { setImmediate as tick } from "node:timers/promises";
import { voiceClaim, rivalMessage } from "../web/rivals.js";
import { audioEngine } from "../web/audio.js";

const AGENT = "VRCXD's PC agent";
// Stands in for the Rust side: it holds the claim, or gives it up with the name of a rival.
function backend() {
  const b = { held: false, rival: null, fail: false, calls: [], gates: null, busy: 0, overlap: 0 };
  b.invoke = async (name, args) => {
    assert.equal(name, "rivals");
    b.calls.push(args);
    b.overlap = Math.max(b.overlap, ++b.busy);
    try {
      if (b.gates) await new Promise((open) => b.gates.push(open));
      if (b.fail) throw Error("no such command");
      const rival = args.listening && !args.anyway ? b.rival : null;
      b.held = args.listening && !rival;
      return { rival };
    } finally {
      b.busy--;
    }
  };
  return b;
}
const settle = async () => {
  for (let i = 0; i < 5; i++) await tick();
};
const open = async (b) => {
  const gates = b.gates;
  b.gates = null;
  gates.forEach((go) => go());
  await settle();
};
function setup() {
  const b = backend(),
    seen = [];
  return { b, seen, claim: voiceClaim(b.invoke, (...args) => seen.push(args)) };
}

test("a claim is taken, kept, and released", async () => {
  const { b, seen, claim } = setup();
  await settle();
  assert.deepEqual(b.calls, [{ listening: false, anyway: false }], "a reload leaves nothing held");
  assert.equal(await claim.take(), true);
  assert.equal(b.held, true);
  claim.release();
  claim.release();
  await settle();
  assert.equal(b.held, false);
  assert.equal(b.calls.length, 3, "nothing to release twice");
  assert.deepEqual(seen, []);
});
test("a rival refuses the start, and listening anyway is for this session", async () => {
  const { b, seen, claim } = setup();
  b.rival = AGENT;
  assert.equal(await claim.take(), false);
  assert.deepEqual(seen, [[AGENT, false]]);
  claim.insist();
  assert.equal(await claim.take(), true);
  assert.equal(b.held, true);
  claim.release();
  await settle();
  assert.equal(b.held, false);
});
test("a failing check does not stop listening", async () => {
  const { b, seen, claim } = setup();
  b.fail = true;
  assert.equal(await claim.take(), true);
  claim.release();
  assert.deepEqual(seen, []);
});
test("a rival that appears is reported once, by checks that never overlap", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { b, seen, claim } = setup();
  await claim.take();
  const before = b.calls.length;
  t.mock.timers.tick(3999);
  await settle();
  assert.equal(b.calls.length, before);
  b.gates = [];
  t.mock.timers.tick(1);
  await settle();
  t.mock.timers.tick(60000);
  await settle();
  assert.equal(b.calls.length, before + 1, "a slow check is waited for");
  await open(b);
  b.fail = true;
  t.mock.timers.tick(4000);
  await settle();
  assert.deepEqual(seen, [], "a failed check changes nothing");
  b.fail = false;
  b.rival = AGENT;
  t.mock.timers.tick(4000);
  await settle();
  assert.deepEqual(seen, [[AGENT, true]]);
  assert.equal(b.held, false);
  const after = b.calls.length;
  b.rival = null;
  t.mock.timers.tick(60000);
  await settle();
  assert.equal(b.calls.length, after, "it does not resume by itself");
  assert.equal(b.overlap, 1);
});
test("pausing during a check leaves nothing held and reports nothing", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { b, seen, claim } = setup();
  await claim.take();
  b.gates = [];
  b.rival = AGENT;
  t.mock.timers.tick(4000);
  await settle();
  claim.release();
  await open(b);
  assert.equal(b.held, false);
  assert.deepEqual(seen, []);
});
test("the message names the program and says what to do", () => {
  assert.match(rivalMessage(AGENT, false), /^Not listening\. VRCXD's PC agent is already .*Resume\.$/);
  assert.match(rivalMessage(AGENT, true), /^Paused\. VRCXD's PC agent started .*Resume\.$/);
});

// The microphone, with a count of the streams that are open.
let streams = 0,
  denied = false,
  ended;
function microphone() {
  const track = {
    live: true,
    stop() {
      if (this.live) streams--;
      this.live = false;
    },
  };
  streams++;
  ended = () => track.onended();
  return { getTracks: () => [track], getAudioTracks: () => [track] };
}
const mediaDevices = {
  enumerateDevices: async () => [],
  getUserMedia: async () => {
    if (denied) throw Error("Denied");
    return microphone();
  },
};
Object.defineProperty(globalThis, "navigator", { value: { mediaDevices } });
const nodes = {};
globalThis.document = { querySelector: (id) => (nodes[id] ??= {}) };
globalThis.AudioContext = class {
  audioWorklet = { addModule: async () => {} };
  createMediaStreamSource() {
    return { connect() {} };
  }
  async resume() {}
  async close() {}
};
globalThis.AudioWorkletNode = class {
  port = {};
  connect() {}
};
function engine() {
  const b = backend(),
    settings = { listening: true },
    errors = [];
  let audio;
  const claim = voiceClaim(b.invoke, () => {
    audio.stop();
    settings.listening = false;
  });
  audio = audioEngine(
    b.invoke,
    settings,
    {},
    () => ["computer"],
    () => {},
    () => 1,
    (e) => errors.push(e),
    claim,
  );
  return { b, settings, errors, audio };
}

test("pausing while the claim is on its way opens no microphone", async () => {
  const { b, audio } = engine();
  await settle();
  b.gates = [];
  const start = audio.start();
  await settle();
  assert.equal(streams, 0, "no microphone before the claim");
  audio.stop();
  await open(b);
  await start;
  assert.equal(streams, 0);
  assert.equal(b.held, false);
});
test("quick resume, pause, resume ends listening once with the claim", async () => {
  const { b, audio } = engine();
  await settle();
  b.gates = [];
  const first = audio.start();
  await settle();
  audio.stop();
  const second = audio.start();
  await open(b);
  await Promise.all([first, second]);
  assert.equal(streams, 1);
  assert.equal(b.held, true);
  assert.equal(b.overlap, 1);
  // A settings change stops and starts again.
  audio.stop();
  await audio.start();
  assert.equal(streams, 1);
  assert.equal(b.held, true);
  audio.stop();
  await settle();
  assert.equal(streams, 0);
  assert.equal(b.held, false);
});
test("a microphone that fails or goes away releases the claim", async () => {
  const { b, errors, audio } = engine();
  denied = true;
  await audio.start();
  denied = false;
  await settle();
  assert.equal(errors.length, 1);
  assert.equal(b.held, false);
  await audio.start();
  assert.equal(b.held, true);
  ended();
  await settle();
  assert.equal(b.held, false);
});
test("Record works beside a rival and claims nothing", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { b, settings, audio } = engine();
  settings.listening = false;
  b.rival = AGENT;
  await audio.record();
  assert.equal(streams, 1);
  assert.equal(
    b.calls.some((c) => c.listening),
    false,
  );
  audio.stop();
});

test("the page pauses for a rival, says so, and can listen anyway", async () => {
  const b = backend(),
    profile = { settings: {} };
  const invoke = async (name, args) => {
    if (name === "rivals") return b.invoke(name, args);
    if (name === "profile") {
      if (args.value) Object.assign(profile, structuredClone(args.value));
      return structuredClone(profile);
    }
    if (name === "status") return { avatar: "", values: {}, generation: 0, error: "", notice: "" };
    if (name === "scan") return [];
    return {};
  };
  let api;
  globalThis.window = {
    __TAURI__: { core: { invoke } },
    dispatchEvent: (e) => (api = e.detail.api),
  };
  globalThis.localStorage = { getItem: () => null };
  globalThis.fetch = async () => ({
    json: () => JSON.parse(readFileSync(new URL("../web/game-data.json", import.meta.url))),
  });
  await import("../web/bridge.js");
  // From here on, so that start-up is not held up by it.
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    b.rival = AGENT;
    await api.set_setting("listening", true);
    let s = await api.state();
    assert.equal(s.settings.listening, false);
    assert.match(s.status.rival, /^Not listening\. VRCXD's PC agent/);
    assert.equal(streams, 0);

    b.rival = null;
    await api.set_setting("listening", true);
    s = await api.state();
    assert.equal(s.settings.listening, true);
    assert.equal(s.status.rival, "");
    assert.equal(streams, 1);

    b.rival = AGENT;
    mock.timers.tick(4000);
    await settle();
    s = await api.state();
    assert.equal(s.settings.listening, false);
    assert.match(s.status.rival, /^Paused\. VRCXD's PC agent/);
    assert.equal(streams, 0);

    await api.listen_anyway();
    s = await api.state();
    assert.equal(s.settings.listening, true);
    assert.equal(s.status.rival, "");
    assert.equal(streams, 1);
    assert.equal(JSON.stringify(profile).includes("anyway"), false);

    await api.set_setting("listening", false);
    await settle();
    assert.equal(streams, 0);
    assert.equal(b.held, false);
  } finally {
    mock.timers.reset();
  }
});
