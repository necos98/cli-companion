import { it } from "node:test";
import assert from "node:assert/strict";
import { applyChatEvent, EMPTY_CHAT } from "../src/lib/chatState.ts";
import { turnTotals, usageStats } from "../src/lib/chatUsage.ts";

it("ogni chat conserva l'ultimo contesto anche se cambia la cronologia", () => {
  const usage = { input_tokens: 800, output_tokens: 100, context_tokens: 25, context_window: 100 };
  const state = applyChatEvent(EMPTY_CHAT, { kind: "usage-updated", usage });
  const next = applyChatEvent(state, { kind: "snapshot", items: [] });
  assert.equal(EMPTY_CHAT.usage, null);
  assert.deepEqual(usageStats(next.usage), {
    used: 25,
    limit: 100,
    remaining: 75,
    percent: 25,
    input: 800,
    output: 100,
  });
  const compact = applyChatEvent(next, { kind: "usage-updated", usage: { ...usage, context_tokens: 10 } });
  assert.equal(usageStats(compact.usage).remaining, 90);
});

it("somma solo i turni distinti e usa il transcript se disponibile", () => {
  const turn = { kind: "turn-end", id: "1", usage: { input_tokens: 40, output_tokens: 2 } };
  const state = applyChatEvent(EMPTY_CHAT, { kind: "snapshot", items: [turn, turn, { ...turn, id: "2" }] });
  const totals = turnTotals(state.byId);
  assert.equal(usageStats(totals).input, 80);
  assert.equal(usageStats(totals).output, 4);
  assert.equal(usageStats(totals).percent, null);
  assert.equal(usageStats(totals, { main: { input_tokens: 120 }, context_tokens: 43 }).input, 120);
});

it("distingue gli zeri dai dati assenti e limita il cerchio al 100%", () => {
  assert.equal(usageStats().used, null);
  assert.equal(usageStats({ context_tokens: 0, context_window: 100 }).percent, 0);
  assert.equal(usageStats({ context_tokens: 10, context_window: 0 }).remaining, null);
  assert.equal(usageStats({ context_tokens: 105, context_window: 100 }).percent, 100);
});
