import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { createSpeechQueue } from "../src/lib/voice/speechQueue.ts";
import { UPLINK_MAX_BYTES, createUplink } from "../src/lib/voice/uplink.ts";

const settle = () => new Promise((resolve) => setImmediate(resolve));

/** Una voce e delle casse finte: ogni frase finisce quando lo dice il test. */
function speaker({ broken = [] } = {}) {
  const log = [];
  const prepared = [];
  let finish = null;
  const queue = createSpeechQueue({
    synthesize: async (text) => {
      prepared.push(text);
      if (broken.includes(text)) throw new Error("voce assente");
      return {
        play: (onSound) =>
          new Promise((resolve) => {
            onSound();
            finish = resolve;
          }),
      };
    },
    pause: () => log.push("pausa"),
    resume: () => log.push("riprende"),
    silence: () => {
      log.push("zitto");
      finish?.();
    },
    onSound: (text) => log.push(text),
    onQuiet: () => log.push("fine"),
    onError: (e) => log.push(`errore: ${e.message}`),
  });
  const end = async () => {
    finish();
    await settle();
  };
  return { queue, log, prepared, end };
}

describe("coda delle frasi da leggere", () => {
  it("legge in ordine e prepara la prossima mentre se ne sente una", async () => {
    const { queue, log, prepared, end } = speaker();
    const read = [];
    for (const text of ["uno", "due", "tre"]) queue.say({ text, onRead: () => read.push(text) });
    await settle();
    assert.deepEqual([log, prepared, read], [["uno"], ["uno", "due"], []]);
    await end();
    assert.deepEqual([log, prepared, read], [["uno", "due"], ["uno", "due", "tre"], ["uno"]]);
    await end();
    await end();
    assert.deepEqual(
      [log, read],
      [
        ["uno", "due", "tre", "fine"],
        ["uno", "due", "tre"],
      ],
    );
    assert.equal(queue.busy(), false);
  });

  it("buttarla via zittisce subito e non legge altro", async () => {
    const { queue, log } = speaker();
    const read = [];
    queue.say({ text: "uno", onRead: () => read.push("uno") });
    queue.say({ text: "due" });
    await settle();
    queue.drop();
    await settle();
    assert.deepEqual([log, read, queue.busy()], [["uno", "zitto"], [], false]);
    queue.say({ text: "nuova" });
    await settle();
    assert.equal(log.at(-1), "nuova");
  });

  it("in pausa non comincia nulla, nemmeno ciò che arriva dopo", async () => {
    const { queue, log } = speaker();
    queue.pause();
    queue.say({ text: "uno" });
    await settle();
    assert.deepEqual(log, []);
    queue.resume();
    await settle();
    assert.deepEqual(log, ["uno"]);
  });

  it("buttata via in pausa, riparte pulita", async () => {
    const { queue, log } = speaker();
    queue.say({ text: "vecchia" });
    await settle();
    queue.pause();
    queue.drop();
    queue.say({ text: "nuova" });
    await settle();
    assert.deepEqual(log, ["vecchia", "pausa", "riprende", "zitto", "nuova"]);
  });

  it("una frase che non si prepara non ferma le altre", async () => {
    const { queue, log } = speaker({ broken: ["uno"] });
    queue.say({ text: "uno", onRead: () => assert.fail("non è stata letta") });
    queue.say({ text: "due" });
    await settle();
    assert.deepEqual(log, ["errore: voce assente", "due"]);
  });

  it("chi ha chiesto una frase sa che non si è letta, e può rinunciare alle altre", async () => {
    const { queue, log, end } = speaker({ broken: ["due"] });
    let failed = false;
    const obsolete = () => failed;
    queue.say({ text: "uno", obsolete });
    queue.say({ text: "due", obsolete, onFailed: () => (failed = true) });
    queue.say({ text: "tre", obsolete, onRead: () => assert.fail("si doveva saltare") });
    queue.say({ text: "quattro" });
    await settle();
    await end();
    await end();
    assert.deepEqual(log, ["uno", "errore: voce assente", "quattro", "fine"]);
  });
});

/** Un motore finto che riceve un invio alla volta. */
function engine() {
  const log = { sent: [], lost: 0 };
  let answer = null;
  const wait = (what) => {
    log.sent.push(what);
    return new Promise((resolve, reject) => (answer = { resolve, reject }));
  };
  const uplink = createUplink({
    sendAudio: (pcm) => wait(pcm.length),
    sendSignal: wait,
    onLost: () => log.lost++,
  });
  const done = async () => {
    answer.resolve();
    await settle();
  };
  const refuse = async () => {
    answer.reject(new Error("no"));
    await settle();
  };
  return { uplink, log, done, refuse };
}

describe("audio verso il motore", () => {
  it("un invio alla volta, unendo ciò che si accumula e tenendo i segnali al loro posto", async () => {
    const { uplink, log, done } = engine();
    uplink.audio(new Uint8Array(10));
    uplink.audio(new Uint8Array(20));
    uplink.audio(new Uint8Array(30));
    uplink.signal("release");
    uplink.audio(new Uint8Array(5));
    assert.deepEqual(log.sent, [10]);
    for (let i = 0; i < 3; i++) await done();
    assert.deepEqual(log.sent, [10, 50, "release", 5]);
  });

  it("un invio non supera il limite del backend", async () => {
    const { uplink, log, done } = engine();
    uplink.audio(new Uint8Array(2));
    for (let i = 0; i < 3; i++) uplink.audio(new Uint8Array(UPLINK_MAX_BYTES - 2));
    for (let i = 0; i < 3; i++) await done();
    assert.ok(log.sent.length === 4 && log.sent.every((bytes) => bytes <= UPLINK_MAX_BYTES));
  });

  it("se il motore si ferma lo dice una volta e non accumula", async () => {
    const { uplink, log } = engine();
    for (let i = 0; i < 20; i++) uplink.audio(new Uint8Array(UPLINK_MAX_BYTES));
    assert.equal(log.lost, 1);
    const refused = engine();
    refused.uplink.audio(new Uint8Array(2));
    await refused.refuse();
    refused.uplink.audio(new Uint8Array(2));
    assert.deepEqual([refused.log.sent.length, refused.log.lost], [1, 1]);
  });

  it("dopo la chiusura non parte nulla e un errore non conta", async () => {
    const { uplink, log, refuse } = engine();
    uplink.audio(new Uint8Array(2));
    uplink.close();
    uplink.signal("reset");
    await refuse();
    assert.deepEqual([log.sent, log.lost], [[2], 0]);
  });
});
