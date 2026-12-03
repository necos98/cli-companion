import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { awaitsTerminalAnswer, chatAvailable } from "../src/lib/chat.ts";

const profiles = [
  { agent_id: "con-chat", capabilities: ["hook-events", "chat-bridge"] },
  { agent_id: "senza-chat", capabilities: ["hook-events"] },
];

describe("chatAvailable", () => {
  it("vero solo se il profilo dell'agente dichiara chat-bridge", () => {
    assert.equal(chatAvailable(profiles, "con-chat"), true);
    assert.equal(chatAvailable(profiles, "senza-chat"), false);
  });

  it("falso senza agente riconosciuto", () => {
    assert.equal(chatAvailable(profiles, null), false);
  });

  it("falso per un agente senza profilo o senza profili", () => {
    assert.equal(chatAvailable(profiles, "sconosciuto"), false);
    assert.equal(chatAvailable([], "con-chat"), false);
  });
});

describe("awaitsTerminalAnswer", () => {
  it("vero per un permesso o una domanda in attesa", () => {
    assert.equal(awaitsTerminalAnswer({ phase: "needs-input", waitKind: "permission" }), true);
    assert.equal(awaitsTerminalAnswer({ phase: "needs-input", waitKind: "question" }), true);
    assert.equal(awaitsTerminalAnswer({ phase: "needs-input" }), true);
  });

  it("falso se l'agente attende solo il prossimo prompt", () => {
    assert.equal(awaitsTerminalAnswer({ phase: "needs-input", waitKind: "idle" }), false);
  });

  it("falso in ogni altra fase, a sessione finita o senza agente", () => {
    assert.equal(awaitsTerminalAnswer({ phase: "running" }), false);
    assert.equal(awaitsTerminalAnswer({ phase: "needs-input", waitKind: "permission", ended: true }), false);
    assert.equal(awaitsTerminalAnswer(undefined), false);
  });
});
