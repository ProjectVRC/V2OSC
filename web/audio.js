export function audioEngine(
  invoke,
  settings,
  providers,
  words,
  interpret,
  generation,
  report,
  claim = { take: async () => true, release() {} },
) {
  let warn = [],
    stream,
    context,
    epoch = 0,
    manual = false,
    stopCapture,
    busy = false,
    mic = "",
    sound = "",
    devices = [],
    playing = 0;
  const list = async () => {
    devices = await navigator.mediaDevices.enumerateDevices();
  };
  list().catch(() => {});
  const find = (kind, name) => devices.find((d) => d.kind === kind && d.label === name);
  const names = (kind) =>
    devices
      .filter((d) => d.kind === kind && d.label && !["default", "communications"].includes(d.deviceId))
      .map((d) => d.label);
  const system = (kind) => devices.find((d) => d.kind === kind && d.deviceId === "default")?.label || "";
  async function play(src) {
    const audio = new Audio(src);
    audio.volume = settings.volume / 100;
    const output = find("audiooutput", settings.speaker);
    if (output && audio.setSinkId) await audio.setSinkId(output.deviceId);
    playing++;
    try {
      await new Promise((resolve, reject) => {
        audio.onended = resolve;
        audio.onerror = () => reject(Error("Cannot play audio"));
        audio.play().catch(reject);
      });
      sound = "";
    } finally {
      playing--;
    }
  }
  function chime(name, force = false) {
    if (force || settings["sound_" + name])
      play("sounds/" + name + ".wav").catch((e) => (sound = String(e)));
  }
  async function speak(text) {
    if (!settings.feedback || !providers.tts) return;
    const raw = atob(await invoke("speak", { text }));
    const view = new DataView(new ArrayBuffer(44 + raw.length));
    for (const [offset, str] of [
      [0, "RIFF"],
      [8, "WAVEfmt "],
      [36, "data"],
    ])
      [...str].forEach((c, i) => view.setUint8(offset + i, c.charCodeAt(0)));
    for (const [offset, n] of [
      [4, 36 + raw.length],
      [16, 16],
      [20, 65537],
      [24, 24000],
      [28, 48000],
      [32, 1048578],
      [40, raw.length],
    ])
      view.setUint32(offset, n, true);
    new Uint8Array(view.buffer, 44).set(Uint8Array.from(raw, (c) => c.charCodeAt(0)));
    const url = URL.createObjectURL(new Blob([view.buffer], { type: "audio/wav" }));
    try {
      await play(url);
    } finally {
      URL.revokeObjectURL(url);
    }
  }
  function stop() {
    epoch++;
    claim.release();
    stream?.getTracks().forEach((t) => t.stop());
    context?.close().catch(() => {});
    stream = context = stopCapture = null;
    manual = false;
    mic = "";
    document.querySelector("#record").textContent = "Record";
  }
  async function start(once = false) {
    stop();
    const ticket = epoch;
    if (!once && !settings.listening) return;
    manual = once;
    mic = "Starting microphone…";
    try {
      // Record is deliberate, so only continuous listening has to be alone.
      if (!once && !(await claim.take())) return;
      await list();
      if (epoch !== ticket) return;
      const input = find("audioinput", settings.mic);
      if (settings.mic && !input) throw Error("Microphone disconnected");
      const src = await navigator.mediaDevices.getUserMedia({
        audio: {
          channelCount: 1,
          echoCancellation: true,
          ...(input ? { deviceId: { exact: input.deviceId } } : {}),
        },
      });
      if (epoch !== ticket) {
        src.getTracks().forEach((t) => t.stop());
        return;
      }
      stream = src;
      stream.getAudioTracks()[0].onended = () => {
        if (ticket === epoch) {
          stop();
          mic = "Microphone disconnected";
        }
      };
      await list();
      if (epoch !== ticket) return;
      const ctx = (context = new AudioContext({ sampleRate: 16000 }));
      await ctx.audioWorklet.addModule("capture.js");
      if (epoch !== ticket) return;
      const node = new AudioWorkletNode(ctx, "capture");
      ctx.createMediaStreamSource(src).connect(node);
      node.connect(ctx.destination);
      await ctx.resume();
      if (epoch !== ticket) return;
      mic = "ok";
      let buffer = [],
        quiet = 0,
        hot = once,
        stamp = generation();
      const streaming = !once && !settings.remote;
      let recognizer = "",
        grammar = "",
        history = [],
        began = 0,
        processing = false;
      async function handle(result, audio, expected, version, started) {
        const valid = () => expected === epoch && version === generation();
        if (!valid()) return;
        warn = result.unknown;
        const tokens = result.result || [],
          vocabulary = words(),
          wake = vocabulary[0].split(" ");
        const confident =
          tokens.length &&
          tokens.every((t) => t.word !== "[unk]") &&
          tokens.reduce((n, t) => n + t.conf, 0) >= 0.6 * tokens.length;
        const retryable =
          tokens.length > wake.length &&
          wake.every((w, i) => tokens[i].word === w && tokens[i].conf >= 0.6);
        if (!confident && !retryable) return;
        const text = confident ? result.text : wake.join(" ") + " [unk]";
        const retry = retryable && settings.whisper;
        const outcome = await interpret(text, retry, false, started);
        if (outcome !== "retry" || !retry || !valid()) return;
        const remote = settings.retryRemote && providers.stt;
        const heard = new Set(text.split(" "));
        const relevant = (word) => word.split(" ").some((w) => heard.has(w));
        const names = vocabulary
          .slice(1)
          .filter((w) => !/[0-9]/.test(w))
          .reverse()
          .sort((a, b) => Number(relevant(b)) - Number(relevant(a)));
        const hint = [vocabulary[0], ...names.slice(0, 80)].join(", ").slice(0, 480);
        const second = remote
          ? await invoke("transcribe", { audio: audio.slice(-128000) })
          : await invoke("local_whisper", { audio, hint });
        if (valid() && settings.whisper) await interpret(second, false, true, started);
      }
      // Keep feeding Vosk in order, including silence. Only keep audio for a
      // second pass when the user enabled retries. Never queue across avatars.
      async function pump() {
        if (processing) return;
        processing = true;
        try {
          while (ticket === epoch && buffer.length >= 4000) {
            const version = generation(),
              vocabulary = words();
            const key = JSON.stringify([version, vocabulary]);
            if (grammar !== key) {
              grammar = key;
              recognizer = crypto.randomUUID();
              history = [];
              began = 0;
            }
            const audio = buffer.splice(0, 4000);
            if (settings.whisper) {
              history.push(audio);
              if (history.length > 40) history.shift();
            }
            const result = await invoke("offline", { audio, words: vocabulary, session: recognizer });
            if (ticket !== epoch || version !== generation()) continue;
            if ("partial" in result) {
              if (result.partial && !began) began = Date.now() - 500;
              continue;
            }
            const clip = history.flat(),
              started = began || Date.now();
            history = [];
            began = 0;
            try {
              await handle(result, clip, ticket, version, started);
            } catch (e) {
              report(e);
              chime("error");
            }
          }
        } catch (e) {
          if (ticket === epoch) {
            stop();
            mic = String(e);
            report(e);
          }
        } finally {
          processing = false;
        }
      }
      async function finish() {
        if (ticket !== epoch || busy) return;
        const audio = buffer.slice(0, 128000),
          version = stamp;
        buffer = [];
        hot = false;
        quiet = 0;
        if (once) stop();
        const expected = epoch;
        busy = true;
        try {
          if (audio.length < 2500) return;
          if (once && !providers.stt) {
            const result = await invoke("offline", { audio, words: words(), session: null });
            await handle(result, audio, expected, version, Date.now());
          } else {
            const text = await invoke("transcribe", { audio });
            if (expected === epoch && version === generation()) await interpret(text);
          }
        } catch (e) {
          report(e);
          chime("error");
        } finally {
          busy = false;
          if (once && expected === epoch && settings.listening) start();
        }
      }
      stopCapture = finish;
      if (once) document.querySelector("#record").textContent = "Stop";
      node.port.onmessage = ({ data }) => {
        if (ticket !== epoch || busy || playing) return;
        if (streaming) {
          if (stamp !== generation() || buffer.length > 160000) {
            buffer = [];
            grammar = "";
            stamp = generation();
          }
          for (const x of data) buffer.push(Math.round(Math.min(1, Math.max(-1, x)) * 32767));
          if (buffer.length >= 4000) pump();
          return;
        }
        const rms = Math.sqrt(data.reduce((s, v) => s + v * v, 0) / data.length);
        if (rms > 0.018) {
          if (!hot) stamp = generation();
          hot = true;
          quiet = 0;
        } else quiet += data.length;
        for (const x of data) buffer.push(Math.round(Math.min(1, Math.max(-1, x)) * 32767));
        if (!hot && buffer.length > 4000) buffer.splice(0, buffer.length - 4000);
        if (buffer.length >= 128000 || (!once && hot && quiet > 9600)) finish();
      };
      if (once)
        setTimeout(() => {
          if (ticket === epoch) finish();
        }, 8000);
    } catch (e) {
      if (epoch === ticket) {
        stop();
        mic = String(e);
        report(e);
      }
    }
  }
  navigator.mediaDevices.ondevicechange = async () => {
    await list();
    if (settings.listening && !manual) start();
  };
  return {
    start,
    stop,
    chime,
    speak,
    names,
    system,
    record: () => (manual ? stopCapture?.() : start(true)),
    status: () => ({
      warn,
      mic,
      sound,
      whisper:
        settings.whisper && !settings.retryRemote && !providers.localWhisper
          ? "Local Whisper model missing. Run prepare-offline.ps1."
          : "",
    }),
  };
}
