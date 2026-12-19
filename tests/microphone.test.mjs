import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { createMicrophone } from "../src/lib/microphone.ts";

const settle = () => new Promise((resolve) => setImmediate(resolve));

/** Un microfono finto: il permesso si concede o si nega a mano. */
function setup({ supported = true, startFails = false } = {}) {
  const log = { errors: [], outcomes: [], started: 0, pageListeners: new Set(), streams: [], recorders: [] };
  let answer;
  const mic = createMicrophone({
    supported: () => supported,
    open: () => new Promise((resolve, reject) => (answer = { resolve, reject })),
    recorder: () => {
      const recorder = {
        state: "inactive",
        mimeType: "audio/webm",
        start() {
          if (startFails) throw new Error("avvio fallito");
          this.state = "recording";
        },
        stop() {
          this.state = "inactive";
          this.ondataavailable?.({ data: new Blob(["voce"]) });
          this.onstop?.();
        },
      };
      log.recorders.push(recorder);
      return recorder;
    },
    openForListening: () => new Promise((resolve, reject) => (answer = { resolve, reject })),
    capture: async (stream, onAudio) => {
      if (startFails) throw new Error("audio non leggibile");
      stream.hears = onAudio;
      return () => (stream.captured = false);
    },
    onPageHide: (listener) => {
      log.pageListeners.add(listener);
      return () => log.pageListeners.delete(listener);
    },
    onError: (scope) => log.errors.push(scope),
  });
  const record = (maxSeconds = 60) =>
    mic.record({ maxSeconds, onStarted: () => log.started++, onEnd: (o) => log.outcomes.push(o) });
  const grant = async () => {
    const stream = { live: true, captured: true, ended: [] };
    const track = { stop: () => (stream.live = false), addEventListener: (_, run) => stream.ended.push(run) };
    stream.getTracks = () => [track];
    log.streams.push(stream);
    answer.resolve(stream);
    await settle();
  };
  const deny = async (name) => {
    answer.reject(Object.assign(new Error("no"), { name }));
    await settle();
  };
  return { mic, log, record, grant, deny };
}

describe("microfono dell'app", () => {
  it("registra, si ferma e consegna l'audio a microfono già rilasciato", async () => {
    const { mic, log, record, grant } = setup();
    const recording = record();
    assert.equal(mic.busy.getState(), true);
    assert.equal(log.started, 0);
    await grant();
    assert.equal(log.started, 1);
    recording.stop();
    assert.equal(log.streams[0].live, false);
    assert.equal(mic.busy.getState(), false);
    assert.equal(log.pageListeners.size, 0);
    assert.equal(log.outcomes.length, 1);
    assert.equal(log.outcomes[0].kind, "finished");
    assert.equal(await log.outcomes[0].recording.text(), "voce");
    // Dopo la fine i comandi non fanno nulla.
    recording.stop();
    recording.cancel();
    assert.equal(log.outcomes.length, 1);
  });

  it("una registrazione alla volta, anche mentre si aspetta il permesso", async () => {
    const { log, record, grant } = setup();
    const first = record();
    assert.equal(record(), null);
    await grant();
    assert.equal(record(), null);
    first.cancel();
    assert.notEqual(record(), null);
    assert.deepEqual(log.outcomes, [{ kind: "cancelled" }]);
  });

  it("annullare scarta i dati e rilascia il microfono", async () => {
    const { log, record, grant } = setup();
    const recording = record();
    await grant();
    recording.cancel();
    assert.equal(log.streams[0].live, false);
    assert.equal(log.recorders[0].state, "inactive");
    assert.deepEqual(log.outcomes, [{ kind: "cancelled" }]);
  });

  it("un permesso concesso dopo l'annullamento non lascia il microfono aperto", async () => {
    const { log, record, grant } = setup();
    record().stop();
    await grant();
    assert.equal(log.streams[0].live, false);
    assert.equal(log.started, 0);
    assert.equal(log.recorders.length, 0);
    assert.deepEqual(log.outcomes, [{ kind: "cancelled" }]);
  });

  it("permesso negato, microfono assente e non supportato hanno ognuno il loro messaggio", async () => {
    const messages = new Set();
    for (const name of ["NotAllowedError", "NotFoundError"]) {
      const { mic, log, record, deny } = setup();
      record();
      await deny(name);
      assert.equal(log.outcomes[0].kind, "failed");
      assert.equal(mic.busy.getState(), false);
      messages.add(log.outcomes[0].message);
    }
    const { mic, log, record } = setup({ supported: false });
    record();
    assert.equal(log.outcomes[0].kind, "failed");
    assert.equal(mic.busy.getState(), false);
    messages.add(log.outcomes[0].message);
    assert.equal(messages.size, 3);
  });

  it("un errore all'avvio o durante la registrazione rilascia il microfono", async () => {
    const atStart = setup({ startFails: true });
    atStart.record();
    await atStart.grant();
    assert.equal(atStart.log.streams[0].live, false);
    assert.equal(atStart.log.outcomes[0].kind, "failed");

    const during = setup();
    during.record();
    await during.grant();
    during.log.recorders[0].onerror({});
    during.log.recorders[0].stop();
    assert.equal(during.log.streams[0].live, false);
    assert.deepEqual(
      during.log.outcomes.map((o) => o.kind),
      ["failed"],
    );
    assert.equal(during.log.errors.length, 1);
  });

  it("si ferma da solo alla durata massima", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const { log, record, grant } = setup();
    record(300);
    await grant();
    t.mock.timers.tick(299_999);
    assert.equal(log.outcomes.length, 0);
    t.mock.timers.tick(1);
    assert.equal(log.outcomes[0].kind, "finished");
    assert.equal(log.streams[0].live, false);
  });

  it("la chiusura della finestra annulla", async () => {
    const { log, record, grant } = setup();
    record();
    await grant();
    for (const listener of [...log.pageListeners]) listener();
    assert.equal(log.streams[0].live, false);
    assert.deepEqual(log.outcomes, [{ kind: "cancelled" }]);
  });
});

describe("ascolto continuo della conversazione a voce", () => {
  const listening = () => {
    const env = setup();
    const heard = [];
    const listen = () =>
      env.mic.listen({
        onStarted: () => env.log.started++,
        onAudio: (samples) => heard.push(samples.length),
        onEnd: (outcome) => env.log.outcomes.push(outcome),
      });
    return { ...env, heard, listen };
  };

  it("passa l'audio finché non si chiude, poi rilascia tutto", async () => {
    const { mic, log, heard, listen, grant } = listening();
    const ear = listen();
    await grant();
    const [stream] = log.streams;
    stream.hears(new Int16Array(512));
    assert.deepEqual([log.started, heard, mic.busy.getState(), mic.listening.getState()], [1, [512], true, true]);
    ear.close();
    stream.hears(new Int16Array(512));
    ear.close();
    assert.deepEqual([stream.live, stream.captured, heard], [false, false, [512]]);
    assert.deepEqual([mic.busy.getState(), mic.listening.getState(), log.pageListeners.size], [false, false, 0]);
    assert.deepEqual(log.outcomes, [{ kind: "closed" }]);
  });

  it("non si usa insieme a una registrazione, in nessuno dei due sensi", async () => {
    const { mic, record, listen, grant } = listening();
    const ear = listen();
    await grant();
    assert.equal(record(), null);
    ear.close();
    const recording = record();
    assert.equal(mic.listening.getState(), false);
    assert.equal(listen(), null);
    recording.cancel();
  });

  it("cuffie scollegate, permesso negato e finestra chiusa lo rilasciano, ognuno con il suo motivo", async () => {
    const unplugged = listening();
    unplugged.listen();
    await unplugged.grant();
    unplugged.log.streams[0].ended[0]();
    assert.match(unplugged.log.outcomes[0].message, /scollegato/);
    assert.equal(unplugged.log.streams[0].live, false);

    const denied = listening();
    denied.listen();
    await denied.deny("NotAllowedError");
    assert.match(denied.log.outcomes[0].message, /negato/);
    assert.equal(denied.mic.busy.getState(), false);

    const hidden = listening();
    hidden.listen();
    await hidden.grant();
    for (const run of [...hidden.log.pageListeners]) run();
    assert.deepEqual([hidden.log.streams[0].live, hidden.log.outcomes], [false, [{ kind: "closed" }]]);
  });

  it("chiuso mentre si aspetta il permesso, o se l'audio non si legge, non resta aperto", async () => {
    const early = listening();
    early.listen().close();
    await early.grant();
    assert.deepEqual([early.log.streams[0].live, early.log.started], [false, 0]);

    const env = setup({ startFails: true });
    env.mic.listen({ onStarted: () => assert.fail(), onAudio: () => {}, onEnd: (o) => env.log.outcomes.push(o) });
    await env.grant();
    assert.deepEqual([env.log.streams[0].live, env.log.outcomes[0].kind], [false, "failed"]);
  });
});
