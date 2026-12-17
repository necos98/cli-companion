import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  ATTENTION_SEQUENCE,
  COMPLETION_SEQUENCE,
  DING_SEQUENCE,
  pickSound,
  playAttention,
  playDing,
  setCustomSound,
} from "../src/lib/notifySound.ts";

describe("scelta del suono di notifica", () => {
  it("senza suoni personalizzati suonano le sequenze di sempre", () => {
    assert.deepEqual(pickSound("ding", {}), { kind: "sequence", sequence: DING_SEQUENCE });
    assert.deepEqual(pickSound("attention", {}), { kind: "sequence", sequence: ATTENTION_SEQUENCE });
    assert.deepEqual(pickSound("completion", {}), { kind: "sequence", sequence: COMPLETION_SEQUENCE });
    assert.notDeepEqual(COMPLETION_SEQUENCE, DING_SEQUENCE);
    assert.notDeepEqual(COMPLETION_SEQUENCE, ATTENTION_SEQUENCE);
    assert.deepEqual(pickSound("ding", { ding: null }), { kind: "sequence", sequence: DING_SEQUENCE });
  });

  it("un suono personalizzato vale solo per il suo tipo", () => {
    const custom = { id: "mio" };
    assert.deepEqual(pickSound("ding", { ding: custom }), { kind: "custom", buffer: custom });
    assert.deepEqual(pickSound("attention", { ding: custom }), { kind: "sequence", sequence: ATTENTION_SEQUENCE });
    assert.deepEqual(pickSound("attention", { ding: null, attention: custom }), { kind: "custom", buffer: custom });
  });

  it("senza audio (fuori dal browser) suonare non lancia, anche con un suono personalizzato", () => {
    setCustomSound("ding", {});
    assert.doesNotThrow(() => playDing());
    setCustomSound("ding", null);
    assert.doesNotThrow(() => playAttention());
  });
});
