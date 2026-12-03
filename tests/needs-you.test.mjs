import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { attentionInfo } from "../src/lib/needsYou.ts";

describe("attentionInfo", () => {
  it("domanda: il testo e le risposte suggerite", () => {
    const info = attentionInfo({
      question: { text: "  Quale branch?  ", options: ["main", "dev"] },
      worker_status: "awaiting_answer",
      last_report: "ignorato",
    });
    assert.deepEqual(info, { label: "DOMANDA", text: "Quale branch?", options: ["main", "dev"] });
  });

  it("domanda senza opzioni ne' testo", () => {
    const info = attentionInfo({ question: { text: "  " }, worker_status: null, last_report: null });
    assert.deepEqual(info, { label: "DOMANDA", text: null, options: [] });
  });

  it("needs_input: permesso, con l'ultimo report se c'e'", () => {
    const info = attentionInfo({ worker_status: "needs_input", last_report: "Bash: cargo test" });
    assert.deepEqual(info, { label: "PERMESSO", text: "Bash: cargo test", options: [] });
  });

  it("worker fermo: in attesa, senza report non c'e' testo", () => {
    const info = attentionInfo({ worker_status: "idle", last_report: null });
    assert.deepEqual(info, { label: "IN ATTESA", text: null, options: [] });
  });

  it("accorcia un report lungo", () => {
    const info = attentionInfo({ worker_status: "needs_input", last_report: "x".repeat(500) });
    assert.ok(info.text.length <= 160);
    assert.ok(info.text.endsWith("…"));
  });
});
