import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  DICTATION_SAMPLE_RATE as RATE,
  dictationButton,
  dictationInstalled,
  downloadBytes,
  formatClock,
  hasSound,
  insertSpoken,
} from "../src/lib/dictation.ts";
import { createComposerCarets } from "../src/lib/composerCaret.ts";
import { createDictationStore } from "../src/stores/dictation.ts";

const tone = (seconds, volume) =>
  Float32Array.from({ length: Math.round(seconds * RATE) }, (_, i) => volume * Math.sin(i / 5));

const status = (patch = {}) => ({
  unavailable_reason: null,
  settings: { model: "base", language: "italian" },
  engine_installed: false,
  engine_bytes: 5,
  engine_version: "1",
  engine_source: "origine del motore",
  models_source: "origine dei modelli",
  models: [
    { model: "base", installed: false, bytes: 100 },
    { model: "small", installed: true, bytes: 400 },
  ],
  disk_bytes: 400,
  ...patch,
});

describe("dettatura: suono e testo", () => {
  it("riconosce il silenzio, il rumore di fondo e gli schiocchi isolati", () => {
    assert.equal(hasSound(new Float32Array(0), RATE), false);
    assert.equal(hasSound(new Float32Array(RATE * 3), RATE), false);
    assert.equal(hasSound(tone(3, 0.001), RATE), false);
    const click = new Float32Array(RATE * 2);
    click.set(tone(0.02, 0.9), RATE);
    assert.equal(hasSound(click, RATE), false);
    assert.equal(hasSound(tone(0.1, 0.5), RATE), false, "troppo corta");
  });

  it("sente anche una voce bassa in mezzo al silenzio", () => {
    const quiet = new Float32Array(RATE * 5);
    quiet.set(tone(0.4, 0.01), RATE * 2);
    assert.equal(hasSound(quiet, RATE), true);
  });

  it("inserisce al cursore senza togliere nulla", () => {
    assert.deepEqual(insertSpoken("", null, "Ciao."), { text: "Ciao.", caret: 5 });
    assert.deepEqual(insertSpoken("Prima", null, "dopo"), { text: "Prima dopo", caret: 10 });
    assert.deepEqual(insertSpoken("uno tre", 3, "due"), { text: "uno due tre", caret: 7 });
    assert.deepEqual(insertSpoken("uno tre", 4, "due"), { text: "uno due tre", caret: 8 });
    assert.deepEqual(insertSpoken("riga\n", 5, "nuova"), { text: "riga\nnuova", caret: 10 });
    assert.deepEqual(insertSpoken("vedi ().", 6, "qui"), { text: "vedi (qui).", caret: 9 });
  });

  it("un cursore oltre la fine vale la fine", () => {
    assert.deepEqual(insertSpoken("ab", 99, "c"), { text: "ab c", caret: 4 });
  });

  it("formatta il tempo", () => {
    assert.equal(formatClock(-1), "0:00");
    assert.equal(formatClock(65.9), "1:05");
    assert.equal(formatClock(300), "5:00");
  });
});

describe("dettatura: installazione e pulsante", () => {
  it("serve il motore e proprio il modello scelto", () => {
    assert.equal(dictationInstalled(status({ engine_installed: true })), false);
    const small = { model: "small", language: "auto" };
    assert.equal(dictationInstalled(status({ settings: small })), false);
    assert.equal(dictationInstalled(status({ settings: small, engine_installed: true })), true);
  });

  it("si scarica solo ciò che manca", () => {
    assert.equal(downloadBytes(status(), "base"), 105);
    assert.equal(downloadBytes(status(), "small"), 5);
    assert.equal(downloadBytes(status({ engine_installed: true }), "base"), 100);
    assert.equal(downloadBytes(status({ engine_installed: true }), "small"), 0);
  });

  const button = (patch) =>
    dictationButton({
      tabId: "a",
      phase: { kind: "idle" },
      status: status(),
      microphoneBusy: false,
      writable: true,
      ...patch,
    });

  it("l'etichetta segue la fase del tab", () => {
    assert.deepEqual([button({}).icon, button({}).disabled], ["microphone", false]);
    const recording = button({ phase: { kind: "recording", tabId: "a", since: 0 }, microphoneBusy: true });
    assert.equal(recording.icon, "stop");
    assert.equal(recording.disabled, false);
    const labels = ["requesting", "recording", "transcribing"].map(
      (kind) => button({ phase: { kind, tabId: "a", since: 0 }, microphoneBusy: true }).label,
    );
    assert.equal(new Set([button({}).label, ...labels]).size, 4);
  });

  it("è fermo se detta un altro tab, se il microfono è in uso o se non si può scrivere", () => {
    assert.equal(button({ phase: { kind: "transcribing", tabId: "b" } }).disabled, true);
    assert.equal(button({ microphoneBusy: true }).disabled, true);
    const conversing = button({ microphoneBusy: true, conversing: true });
    assert.ok(conversing.disabled && conversing.title.includes("conversazione con l'assistente"), conversing.title);
    assert.equal(button({ writable: false }).disabled, true);
  });

  it("dove la dettatura non funziona resta cliccabile e dice il motivo", () => {
    const view = button({ status: status({ unavailable_reason: "Solo su Windows." }) });
    assert.equal(view.disabled, false);
    assert.equal(view.title, "Solo su Windows.");
  });
});

describe("dettatura: archivio", () => {
  it("una fase nuova toglie il problema, che appartiene al suo tab", () => {
    const store = createDictationStore();
    store.phaseChanged({ kind: "requesting", tabId: "a" });
    store.failed("a", "niente microfono");
    assert.deepEqual(store.getState().phase, { kind: "idle" });
    store.problemDismissed("b");
    assert.deepEqual(store.getState().problem, { tabId: "a", message: "niente microfono" });
    store.phaseChanged({ kind: "requesting", tabId: "b" });
    assert.equal(store.getState().problem, null);
  });

  it("un avanzamento in ritardo non riapre l'installazione", () => {
    const store = createDictationStore();
    const progress = { step: "downloading", done_bytes: 1, total_bytes: 2 };
    store.installStarted("small");
    store.installAdvanced(progress);
    assert.deepEqual(store.getState().install, { model: "small", progress });
    store.installEnded("disco pieno");
    store.installAdvanced(progress);
    assert.equal(store.getState().install, null);
    assert.equal(store.getState().installError, "disco pieno");
    store.installStarted("base");
    assert.equal(store.getState().installError, null);
  });
});

describe("cursori dei composer", () => {
  it("legge il campo montato e, dopo, ne ricorda la posizione", () => {
    const carets = createComposerCarets();
    assert.equal(carets.get("a"), null);
    let caret = 3;
    const detach = carets.attach("a", { read: () => caret, place: (c) => (caret = c) });
    assert.equal(carets.get("a"), 3);
    carets.place("a", 7);
    assert.equal(caret, 7);
    detach();
    caret = 1;
    assert.equal(carets.get("a"), 7);
    carets.place("a", 9);
    assert.equal(carets.get("a"), 9);
    carets.forget("a");
    assert.equal(carets.get("a"), null);
  });

  it("un campo rimontato non è staccato dal vecchio", () => {
    const carets = createComposerCarets();
    const detachOld = carets.attach("a", { read: () => 1, place: () => {} });
    carets.attach("a", { read: () => 2, place: () => {} });
    detachOld();
    assert.equal(carets.get("a"), 2);
  });
});
