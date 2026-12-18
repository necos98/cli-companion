// fase 4a: chat. Il chatKeeper seguito senza aprire la chat (intestazione e
// titolo) e la pulizia della sessione alla chiusura del tab.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { createChatKeeper } from "../src/lib/chatKeeper.ts";

const flush = () => new Promise((resolve) => setImmediate(resolve));
const user = (id, text) => ({ kind: "user", id, text, origin: "chat", truncated: false });

function keeperWithLog() {
  const log = [];
  const opens = [];
  const keeper = createChatKeeper({
    open: async (_tabId, _agentId, deliver) => {
      opens.push(deliver);
      return { permission_reply: true, question_reply: true, interrupt: true };
    },
    close: async (tabId) => {
      log.push(`close:${tabId}`);
    },
    onError: (scope) => log.push(`error:${scope}`),
    forget: async (tabId) => {
      log.push(`forget:${tabId}`);
    },
  });
  return { keeper, log, opens };
}

describe("chatKeeper.observe", () => {
  it("non apre la chat e scatta quando la voce nasce e cambia", async () => {
    const { keeper, opens } = keeperWithLog();
    let calls = 0;
    const stop = keeper.observe("t", () => calls++);
    await flush();
    assert.equal(opens.length, 0, "osservare non apre");
    keeper.subscribe("t", "a", () => {});
    assert.ok(calls >= 1, "la voce nuova avvisa");
    await flush();
    const before = calls;
    opens[0]({ kind: "snapshot", items: [user("1", "ciao")] });
    assert.ok(calls > before);
    assert.equal(keeper.get("t").chat.order.length, 1);
    stop();
    const after = calls;
    opens[0]({ kind: "upsert", item: user("2", "ancora") });
    assert.equal(calls, after, "dopo la disiscrizione nessun avviso");
  });

  it("un tab diverso non avvisa", async () => {
    const { keeper, opens } = keeperWithLog();
    let calls = 0;
    keeper.observe("altro", () => calls++);
    keeper.subscribe("t", "a", () => {});
    await flush();
    opens[0]({ kind: "snapshot", items: [] });
    assert.equal(calls, 0);
  });
});

describe("chatKeeper.close e forget", () => {
  it("la chiusura del tab chiude la chat e poi dimentica la sessione", async () => {
    const { keeper, log } = keeperWithLog();
    keeper.subscribe("t", "a", () => {});
    await flush();
    keeper.close("t");
    await flush();
    await flush();
    assert.deepEqual(log, ["close:t", "forget:t"]);
  });

  it("anche un tab senza chat aperta dimentica la sessione (allegati della bozza)", async () => {
    const { keeper, log } = keeperWithLog();
    keeper.close("mai-aperto");
    await flush();
    assert.deepEqual(log, ["forget:mai-aperto"]);
  });

  it("un cambio di agente chiude la chat ma non dimentica la sessione", async () => {
    const { keeper, log } = keeperWithLog();
    keeper.subscribe("t", "a", () => {});
    await flush();
    keeper.subscribe("t", "b", () => {});
    await flush();
    await flush();
    assert.deepEqual(log, ["close:t"]);
  });
});
