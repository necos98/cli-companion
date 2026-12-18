import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { createChatKeeper } from "../src/lib/chatKeeper.ts";

const flush = () => new Promise((resolve) => setImmediate(resolve));
const FEATURES = { permission_reply: true, question_reply: true, interrupt: false };
const item = (id, text = "x") => ({ kind: "user", id, text, origin: "chat", truncated: false });

/** Integrazione finta: ogni apertura riuscita registra il suo `deliver`. */
function fakeIntegration() {
  const opens = [];
  const closes = [];
  const errors = [];
  let openError = null;
  let closeError = null;
  const keeper = createChatKeeper({
    open: async (tabId, agentId, deliver) => {
      opens.push({ tabId, agentId, deliver });
      if (openError) throw openError;
      return FEATURES;
    },
    close: async (tabId) => {
      closes.push(tabId);
      if (closeError) throw closeError;
    },
    onError: (scope, err) => errors.push({ scope, err }),
  });
  return {
    keeper,
    opens,
    closes,
    errors,
    failOpenWith: (e) => (openError = e),
    failCloseWith: (e) => (closeError = e),
    last: () => opens[opens.length - 1],
  };
}

describe("chatKeeper", () => {
  it("apre alla prima sottoscrizione, non prima", async () => {
    const f = fakeIntegration();
    assert.equal(f.keeper.get("t").status, "loading");
    await flush();
    assert.equal(f.opens.length, 0);
    f.keeper.subscribe("t", "agente", () => {});
    await flush();
    assert.equal(f.opens.length, 1);
    assert.deepEqual([f.opens[0].tabId, f.opens[0].agentId], ["t", "agente"]);
  });

  it("snapshot e aggiornamenti raggiungono il listener; l'apertura riuscita porta a ready", async () => {
    const f = fakeIntegration();
    let calls = 0;
    f.keeper.subscribe("t", "a", () => calls++);
    await flush();
    f.last().deliver({ kind: "snapshot", items: [item("1")] });
    f.last().deliver({ kind: "upsert", item: item("2") });
    const view = f.keeper.get("t");
    assert.equal(view.status, "ready");
    assert.equal(view.error, null);
    assert.deepEqual(view.features, FEATURES);
    assert.deepEqual(view.chat.order, ["1", "2"]);
    assert.ok(calls >= 3);
  });

  it("la vista e' immutabile: oggetto nuovo a ogni cambio, stesso oggetto altrimenti", async () => {
    const f = fakeIntegration();
    f.keeper.subscribe("t", "a", () => {});
    await flush();
    f.last().deliver({ kind: "snapshot", items: [item("1")] });
    const before = f.keeper.get("t");
    assert.equal(f.keeper.get("t"), before);
    f.last().deliver({ kind: "upsert", item: item("2") });
    assert.notEqual(f.keeper.get("t"), before);
    assert.deepEqual(before.chat.order, ["1"]);
  });

  it("senza sottoscrittori gli eventi si applicano ugualmente; il rientro non riapre", async () => {
    const f = fakeIntegration();
    const off = f.keeper.subscribe("t", "a", () => {});
    await flush();
    f.last().deliver({ kind: "snapshot", items: [item("1")] });
    off();
    f.last().deliver({ kind: "upsert", item: item("2") });
    let notified = 0;
    f.keeper.subscribe("t", "a", () => notified++);
    await flush();
    assert.equal(f.opens.length, 1);
    assert.deepEqual(f.keeper.get("t").chat.order, ["1", "2"]);
    f.last().deliver({ kind: "upsert", item: item("3") });
    assert.equal(notified, 1);
  });

  it("un listener disiscritto non e' piu' chiamato", async () => {
    const f = fakeIntegration();
    let calls = 0;
    const off = f.keeper.subscribe("t", "a", () => calls++);
    await flush();
    off();
    const before = calls;
    f.last().deliver({ kind: "snapshot", items: [item("1")] });
    assert.equal(calls, before);
  });

  it("un agente diverso chiude la chat precedente e la riapre", async () => {
    const f = fakeIntegration();
    f.keeper.subscribe("t", "uno", () => {});
    await flush();
    f.last().deliver({ kind: "snapshot", items: [item("1")] });
    const old = f.last();
    f.keeper.subscribe("t", "due", () => {});
    await flush();
    assert.deepEqual(f.closes, ["t"]);
    assert.equal(f.opens.length, 2);
    assert.equal(f.last().agentId, "due");
    assert.deepEqual(f.keeper.get("t").chat.order, []);
    old.deliver({ kind: "upsert", item: item("vecchio") });
    assert.deepEqual(f.keeper.get("t").chat.order, []);
  });

  it("una chat chiusa dalla sorgente si riapre alla sottoscrizione successiva", async () => {
    const f = fakeIntegration();
    const off = f.keeper.subscribe("t", "a", () => {});
    await flush();
    const old = f.last();
    old.deliver({ kind: "closed", reason: null });
    assert.equal(f.keeper.get("t").chat.closed, true);
    off();
    f.keeper.subscribe("t", "a", () => {});
    await flush();
    assert.deepEqual(f.closes, ["t"]);
    assert.equal(f.opens.length, 2);
    assert.equal(f.keeper.get("t").chat.closed, false);
    old.deliver({ kind: "upsert", item: item("vecchio") });
    assert.deepEqual(f.keeper.get("t").chat.order, []);
  });

  it("una chat aperta non si riapre a una nuova sottoscrizione", async () => {
    const f = fakeIntegration();
    f.keeper.subscribe("t", "a", () => {});
    f.keeper.subscribe("t", "a", () => {});
    await flush();
    assert.equal(f.opens.length, 1);
    assert.deepEqual(f.closes, []);
  });

  it("apertura fallita: error con il messaggio, poi retry riapre", async () => {
    const f = fakeIntegration();
    f.failOpenWith("L'agente non supporta la vista Chat");
    f.keeper.subscribe("t", "a", () => {});
    await flush();
    const failed = f.keeper.get("t");
    assert.equal(failed.status, "error");
    assert.equal(failed.error, "L'agente non supporta la vista Chat");
    f.failOpenWith(null);
    f.keeper.retry("t");
    assert.equal(f.keeper.get("t").status, "loading");
    await flush();
    assert.equal(f.opens.length, 2);
    assert.equal(f.keeper.get("t").status, "ready");
    assert.equal(f.keeper.get("t").error, null);
  });

  it("retry senza errore non fa nulla", async () => {
    const f = fakeIntegration();
    f.keeper.subscribe("t", "a", () => {});
    await flush();
    f.keeper.retry("t");
    f.keeper.retry("sconosciuto");
    await flush();
    assert.equal(f.opens.length, 1);
  });

  it("close chiama il backend, toglie la voce e scarta gli eventi successivi", async () => {
    const f = fakeIntegration();
    f.keeper.subscribe("t", "a", () => {});
    await flush();
    const open = f.last();
    f.keeper.close("t");
    await flush();
    assert.deepEqual(f.closes, ["t"]);
    open.deliver({ kind: "snapshot", items: [item("1")] });
    assert.deepEqual(f.keeper.get("t").chat.order, []);
    assert.equal(f.keeper.get("t").status, "loading");
  });

  it("close di un tab mai aperto non chiama il backend", async () => {
    const f = fakeIntegration();
    f.keeper.close("t");
    await flush();
    assert.deepEqual(f.closes, []);
  });

  it("close durante l'apertura aspetta l'esito prima di chiudere nel backend", async () => {
    const order = [];
    let release;
    const keeper = createChatKeeper({
      open: () =>
        new Promise((resolve) => {
          release = () => {
            order.push("open");
            resolve(FEATURES);
          };
        }),
      close: async () => void order.push("close"),
      onError: () => {},
    });
    keeper.subscribe("t", "a", () => {});
    await flush();
    keeper.close("t");
    await flush();
    assert.deepEqual(order, []);
    release();
    await flush();
    assert.deepEqual(order, ["open", "close"]);
  });

  it("un errore di chiusura va a onError", async () => {
    const f = fakeIntegration();
    f.failCloseWith(new Error("boom"));
    f.keeper.subscribe("t", "a", () => {});
    await flush();
    f.keeper.close("t");
    await flush();
    assert.equal(f.errors.length, 1);
    assert.equal(f.errors[0].scope, "chiusura della chat");
    assert.equal(f.errors[0].err.message, "boom");
  });

  it("i tab sono indipendenti", async () => {
    const f = fakeIntegration();
    f.keeper.subscribe("a", "x", () => {});
    f.keeper.subscribe("b", "x", () => {});
    await flush();
    f.opens.find((o) => o.tabId === "a").deliver({ kind: "snapshot", items: [item("1")] });
    assert.deepEqual(f.keeper.get("a").chat.order, ["1"]);
    assert.deepEqual(f.keeper.get("b").chat.order, []);
  });
});
