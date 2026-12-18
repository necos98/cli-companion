import { beforeEach, describe, it } from "node:test";
import assert from "node:assert/strict";
import { DICTATION_SAMPLE_RATE, MICROPHONE_BUSY, NO_WORDS, NOTHING_HEARD } from "../src/lib/dictation.ts";
import { createDictation } from "../src/lib/dictationSession.ts";
import { createDictationStore } from "../src/stores/dictation.ts";

const settle = () => new Promise((resolve) => setImmediate(resolve));
const voice = (seconds = 1) =>
  Float32Array.from({ length: seconds * DICTATION_SAMPLE_RATE }, (_, i) => 0.3 * Math.sin(i / 5));

function wavFormat(wav) {
  const view = new DataView(wav.buffer);
  const rate = view.getUint32(24, true);
  return {
    channels: view.getUint16(22, true),
    rate,
    bits: view.getUint16(34, true),
    seconds: view.getUint32(40, true) / 2 / rate,
  };
}

let world;
let store;
let dictation;

beforeEach(() => {
  world = {
    /** La richiesta data al microfono finto; `null` se è occupato. */
    request: null,
    busy: false,
    cancelledRecordings: 0,
    samples: voice(),
    decodeFails: false,
    wavs: [],
    /** Trascrizione in corso: la conclude il test. */
    answer: null,
    cancelledTranscriptions: 0,
    engineFailures: 0,
    tabs: new Set(["a", "b"]),
    inserted: [],
  };
  store = createDictationStore();
  dictation = createDictation({
    store,
    record: (request) => {
      if (world.busy) return null;
      world.request = request;
      return {
        stop: () => request.onEnd({ kind: "finished", recording: new Blob(["x"]) }),
        cancel: () => {
          world.cancelledRecordings++;
          request.onEnd({ kind: "cancelled" });
        },
      };
    },
    decode: async () => {
      if (world.decodeFails) throw new Error("formato");
      return world.samples;
    },
    transcribe: (wav) => {
      world.wavs.push(wav);
      return new Promise((resolve, reject) => (world.answer = { resolve, reject }));
    },
    cancelTranscription: () => world.cancelledTranscriptions++,
    onEngineFailure: () => world.engineFailures++,
    tabExists: (tabId) => world.tabs.has(tabId),
    insert: (tabId, text) => world.inserted.push([tabId, text]),
    now: () => 1000,
  });
});

const phase = () => store.getState().phase;

async function untilTranscribing(tabId = "a") {
  dictation.start(tabId);
  world.request.onStarted();
  dictation.stop();
  await settle();
}

describe("sequenza della dettatura", () => {
  it("attende il permesso, registra, trascrive e inserisce nel tab di partenza", async () => {
    dictation.start("a");
    assert.deepEqual(phase(), { kind: "requesting", tabId: "a" });
    assert.equal(world.request.maxSeconds, 300);
    world.request.onStarted();
    assert.deepEqual(phase(), { kind: "recording", tabId: "a", since: 1000 });
    dictation.stop();
    await settle();
    assert.deepEqual(phase(), { kind: "transcribing", tabId: "a" });
    assert.deepEqual(wavFormat(world.wavs[0]), { channels: 1, rate: 16_000, bits: 16, seconds: 1 });
    world.answer.resolve("Ciao.");
    await settle();
    assert.deepEqual(phase(), { kind: "idle" });
    assert.deepEqual(world.inserted, [["a", "Ciao."]]);
  });

  it("una alla volta: un secondo avvio non tocca la prima", () => {
    dictation.start("a");
    world.request.onStarted();
    dictation.start("b");
    assert.equal(phase().tabId, "a");
  });

  it("la registrazione arrivata oltre il limite si taglia", async () => {
    world.samples = voice(301);
    await untilTranscribing();
    assert.equal(wavFormat(world.wavs[0]).seconds, 300);
  });

  it("annullare la registrazione non trascrive nulla", async () => {
    dictation.start("a");
    world.request.onStarted();
    dictation.cancel();
    await settle();
    assert.equal(world.cancelledRecordings, 1);
    assert.deepEqual(world.wavs, []);
    assert.deepEqual(phase(), { kind: "idle" });
    assert.equal(store.getState().problem, null);
  });

  it("annullare la trascrizione ferma il motore e ignora un risultato in ritardo", async () => {
    await untilTranscribing();
    dictation.cancel();
    assert.equal(world.cancelledTranscriptions, 1);
    const late = world.answer;
    dictation.start("b");
    late.resolve("in ritardo");
    await settle();
    assert.deepEqual(world.inserted, []);
    assert.deepEqual(phase(), { kind: "requesting", tabId: "b" });
  });

  it("l'errore di una trascrizione annullata non si mostra", async () => {
    await untilTranscribing();
    dictation.cancel();
    world.answer.reject("Trascrizione annullata.");
    await settle();
    assert.equal(store.getState().problem, null);
    assert.equal(world.engineFailures, 0);
  });

  it("silenzio e registrazioni illeggibili non arrivano al motore", async () => {
    world.samples = new Float32Array(DICTATION_SAMPLE_RATE * 2);
    await untilTranscribing();
    assert.equal(store.getState().problem.message, NOTHING_HEARD);
    world.decodeFails = true;
    await untilTranscribing();
    assert.notEqual(store.getState().problem.message, NOTHING_HEARD);
    assert.deepEqual(world.wavs, []);
    assert.deepEqual(phase(), { kind: "idle" });
  });

  it("nessuna parola o un errore del motore danno un messaggio e lasciano ripartire", async () => {
    await untilTranscribing();
    world.answer.resolve("");
    await settle();
    assert.deepEqual(store.getState().problem, { tabId: "a", message: NO_WORDS });
    await untilTranscribing();
    world.answer.reject("Motore non installato.");
    await settle();
    assert.deepEqual(store.getState().problem, { tabId: "a", message: "Motore non installato." });
    assert.equal(world.engineFailures, 1);
    assert.deepEqual(world.inserted, []);
    dictation.start("a");
    assert.equal(phase().kind, "requesting");
  });

  it("microfono negato o già in uso", () => {
    dictation.start("a");
    world.request.onEnd({ kind: "failed", message: "Permesso negato." });
    assert.deepEqual(store.getState().problem, { tabId: "a", message: "Permesso negato." });
    world.busy = true;
    dictation.start("a");
    assert.equal(store.getState().problem.message, MICROPHONE_BUSY);
    assert.deepEqual(phase(), { kind: "idle" });
  });

  it("se la chat esce di vista si ferma e trascrive, e il testo arriva lo stesso", async () => {
    dictation.start("a");
    world.request.onStarted();
    dictation.hidden("b");
    assert.equal(phase().kind, "recording");
    dictation.hidden("a");
    await settle();
    assert.equal(phase().kind, "transcribing");
    // Uscire di nuovo durante la trascrizione non la disturba.
    dictation.hidden("a");
    world.answer.resolve("testo");
    await settle();
    assert.deepEqual(world.inserted, [["a", "testo"]]);
  });

  it("il tab chiuso scarta la sua dettatura, non quella degli altri", async () => {
    await untilTranscribing();
    dictation.tabClosed("b");
    assert.equal(phase().kind, "transcribing");
    dictation.tabClosed("a");
    world.answer.resolve("testo");
    await settle();
    assert.equal(world.cancelledTranscriptions, 1);
    assert.deepEqual(world.inserted, []);
  });

  it("un tab sparito in altro modo non riceve testo", async () => {
    await untilTranscribing();
    world.tabs.delete("a");
    world.answer.resolve("testo");
    await settle();
    assert.deepEqual(world.inserted, []);
    assert.deepEqual(phase(), { kind: "idle" });
  });
});
