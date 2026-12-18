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
    onPageHide: (listener) => {
      log.pageListeners.add(listener);
      return () => log.pageListeners.delete(listener);
    },
    onError: (scope) => log.errors.push(scope),
  });
  const record = (maxSeconds = 60) =>
    mic.record({ maxSeconds, onStarted: () => log.started++, onEnd: (o) => log.outcomes.push(o) });
  const grant = async () => {
    const stream = { live: true, getTracks: () => [{ stop: () => (stream.live = false) }] };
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
