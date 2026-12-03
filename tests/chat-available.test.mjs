import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { chatAvailable } from "../src/lib/chat.ts";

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
