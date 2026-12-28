import test from "node:test";
import assert from "node:assert/strict";
import { setImmediate as tick } from "node:timers/promises";
import { audioEngine } from "../web/audio.js";

const track = { stop() {} };
Object.defineProperty(globalThis, "navigator", {
  value: {
    mediaDevices: {
      enumerateDevices: async () => [],
      getUserMedia: async () => ({
        getTracks: () => [track],
        getAudioTracks: () => [track],
      }),
    },
  },
});
globalThis.document = { querySelector: () => ({}) };
globalThis.AudioContext = class {
  audioWorklet = { addModule: async () => {} };
  createMediaStreamSource() {
    return { connect() {} };
  }
  async resume() {}
  async close() {}
};
let port;
globalThis.AudioWorkletNode = class {
  port = (port = {});
  connect() {}
};

for (const mode of ["local", "remote", "pause", "avatar"]) {
  test("continuous recognition and retry - " + mode, async () => {
    let version = 1,
      finish;
    const calls = [],
      heard = [],
      errors = [];
    const invoke = async (name, args) => {
      calls.push([name, args]);
      if (name !== "offline")
        return new Promise((resolve) => {
          finish = resolve;
        });
      if (calls.length === 1) return { partial: "computer" };
      return {
        result: [
          { word: "computer", conf: 1 },
          { word: "[unk]", conf: 0 },
        ],
        unknown: [],
      };
    };
    const engine = audioEngine(
      invoke,
      { listening: true, whisper: true, retryRemote: mode === "remote" },
      { stt: true, localWhisper: true },
      () => ["computer", "hat on"],
      (text, retry) => {
        heard.push(text);
        if (retry) return "retry";
      },
      () => version,
      (e) => errors.push(e),
    );
    await engine.start();
    port.onmessage({ data: new Float32Array(8000) });
    await tick();
    assert.deepEqual(errors, []);
    assert.deepEqual(
      calls.map(([name]) => name),
      [
        "offline",
        "offline",
        mode === "remote" ? "transcribe" : "local_whisper",
      ],
    );
    assert.ok(calls[0][1].session);
    assert.equal(calls[0][1].session, calls[1][1].session);
    assert.equal(calls[2][1].audio.length, 8000);
    if (mode === "pause") engine.stop();
    if (mode === "avatar") version++;
    finish("computer hat on");
    await tick();
    assert.deepEqual(
      heard,
      mode === "pause" || mode === "avatar"
        ? ["computer [unk]"]
        : ["computer [unk]", "computer hat on"],
    );
    engine.stop();
  });
}
