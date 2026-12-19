import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { NO_VOICE, voiceDownloadBytes, voiceInstalled, voiceProblem } from "../src/lib/voiceStatus.ts";
import { createVoiceStore } from "../src/stores/voice.ts";

const component = (bytes, installed) => ({ title: "x", source: "y", licence: "MIT", bytes, installed });
const status = (patch) => ({
  unavailable_reason: null,
  components: [component(10, true), component(20, false), component(5, false)],
  speaking_voice: "elsa",
  ...patch,
});

describe("cosa manca per parlare", () => {
  it("conta solo i componenti da scaricare", () => {
    assert.equal(voiceInstalled(status()), false);
    assert.equal(voiceDownloadBytes(status()), 25);
    const all = status({ components: [component(10, true)] });
    assert.deepEqual([voiceInstalled(all), voiceDownloadBytes(all)], [true, 0]);
  });

  it("dice perché non si può, prima di proporre un download", () => {
    assert.equal(voiceProblem(status()), null);
    assert.equal(voiceProblem(status({ speaking_voice: null })), NO_VOICE);
    assert.equal(voiceProblem(status({ speaking_voice: null, unavailable_reason: "Solo Windows." })), "Solo Windows.");
  });
});

describe("archivio della voce", () => {
  it("un avanzamento dopo la fine non riapre l'installazione", () => {
    const store = createVoiceStore();
    const progress = { step: "downloading", done_bytes: 1, total_bytes: 2 };
    store.installStarted();
    store.installAdvanced(progress);
    assert.deepEqual(store.getState().install, { progress });
    store.installEnded("rete assente");
    store.installAdvanced(progress);
    assert.deepEqual([store.getState().install, store.getState().installError], [null, "rete assente"]);
  });

  it("il livello avvisa solo quando cambia una tacca", () => {
    const store = createVoiceStore();
    let changes = 0;
    store.level.subscribe(() => changes++);
    for (const level of [0.01, 0.5, 0.51, 0.49, 0.8]) store.levelChanged(level);
    assert.deepEqual([changes, store.level.getState()], [2, 0.8]);
  });
});
