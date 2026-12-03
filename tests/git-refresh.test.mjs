import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { PULL_REQUESTS_POLL_MS, STATUS_POLL_MS, createCoalescedRunner, dueIds } from "../src/lib/gitRefresh.ts";

/** Una promessa che si risolve a comando, per tenere un task "in corso". */
function deferred() {
  let resolve;
  const promise = new Promise((r) => (resolve = r));
  return { promise, resolve };
}

describe("gitRefresh: intervalli", () => {
  it("lo stato si rilegge più spesso delle pull request", () => {
    assert.ok(STATUS_POLL_MS < PULL_REQUESTS_POLL_MS);
  });
});

describe("gitRefresh: dueIds", () => {
  it("mai letto = scaduto; letto da meno dell'intervallo = no; esattamente all'intervallo = sì", () => {
    // a: appena letto, b: 99 ms fa, c: 100 ms fa, d: mai.
    const last = { a: 1000, b: 1000 - 99, c: 1000 - 100 };
    assert.deepEqual(dueIds(["a", "b", "c", "d"], last, 1000, 100), ["c", "d"]);
  });

  it("mantiene l'ordine dato e ignora gli id non richiesti", () => {
    assert.deepEqual(dueIds(["z", "y"], { x: 0 }, 10, 5), ["z", "y"]);
  });

  it("nessun id: nessun risultato", () => {
    assert.deepEqual(dueIds([], {}, 10, 5), []);
  });
});

describe("gitRefresh: createCoalescedRunner", () => {
  it("non sovrappone due esecuzioni della stessa chiave", async () => {
    const gates = [];
    let concurrent = 0;
    let maxConcurrent = 0;
    const run = createCoalescedRunner(async () => {
      concurrent++;
      maxConcurrent = Math.max(maxConcurrent, concurrent);
      const gate = deferred();
      gates.push(gate);
      await gate.promise;
      concurrent--;
    });
    const first = run("a");
    void run("a");
    void run("a");
    assert.equal(gates.length, 1);
    gates[0].resolve();
    await new Promise((r) => setImmediate(r));
    // Le richieste arrivate durante l'esecuzione diventano una sola esecuzione in più.
    assert.equal(gates.length, 2);
    gates[1].resolve();
    await first;
    assert.equal(gates.length, 2);
    assert.equal(maxConcurrent, 1);
  });

  it("chiavi diverse girano insieme", async () => {
    const started = [];
    const gate = deferred();
    const run = createCoalescedRunner(async (key) => {
      started.push(key);
      await gate.promise;
    });
    const all = Promise.all([run("a"), run("b")]);
    assert.deepEqual(started, ["a", "b"]);
    gate.resolve();
    await all;
  });

  it("senza richieste in corso ogni chiamata esegue il task", async () => {
    let calls = 0;
    const run = createCoalescedRunner(async () => {
      calls++;
    });
    await run("a");
    await run("a");
    assert.equal(calls, 2);
  });

  it("un task che fallisce libera la chiave: la richiesta successiva riparte", async () => {
    let calls = 0;
    const run = createCoalescedRunner(async () => {
      calls++;
      if (calls === 1) throw new Error("boom");
    });
    await assert.rejects(run("a"), /boom/);
    await run("a");
    assert.equal(calls, 2);
  });
});
