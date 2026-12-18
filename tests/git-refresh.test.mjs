import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  PULL_REQUESTS_POLL_MS,
  STATUS_POLL_MS,
  createCoalescedRunner,
  createConcurrencyLimit,
  dueIds,
  planFolderReads,
} from "../src/lib/gitRefresh.ts";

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

describe("gitRefresh: planFolderReads", () => {
  const folders = (record) => new Map(Object.entries(record));

  it("rilegge i mai letti e quelli letti da almeno l'età massima", () => {
    const last = { a: { at: 950, folder: "/a" }, b: { at: 900, folder: "/b" } };
    const plan = planFolderReads(folders({ a: "/a", b: "/b", c: "/c" }), last, 1000, 100);
    assert.deepEqual(plan.due, ["b", "c"]);
    assert.deepEqual(plan.reads, {
      a: { at: 950, folder: "/a" },
      b: { at: 1000, folder: "/b" },
      c: { at: 1000, folder: "/c" },
    });
    assert.deepEqual(["a", "b", "c"].map(plan.isCurrent), [true, true, false]);
  });

  it("un'altra cartella: si rilegge subito e il dato precedente non vale più", () => {
    const plan = planFolderReads(folders({ a: "/new" }), { a: { at: 999, folder: "/old" } }, 1000, 100);
    assert.deepEqual(plan.due, ["a"]);
    assert.equal(plan.isCurrent("a"), false);
  });

  it("dimentica i workspace non più visibili: se tornano si rileggono", () => {
    const last = { a: { at: 999, folder: "/a" }, gone: { at: 999, folder: "/g" } };
    const plan = planFolderReads(folders({ a: "/a" }), last, 1000, 100);
    assert.deepEqual([plan.due, plan.isCurrent("gone"), Object.keys(plan.reads)], [[], false, ["a"]]);
    assert.deepEqual(planFolderReads(folders({ a: "/a", gone: "/g" }), plan.reads, 1001, 100).due, ["gone"]);
  });
});

describe("gitRefresh: createConcurrencyLimit", () => {
  const settle = () => new Promise((r) => setImmediate(r));

  it("ne esegue al massimo `max` insieme, le altre nell'ordine di arrivo", async () => {
    const limit = createConcurrencyLimit(2);
    const gates = [];
    const started = [];
    const task = (n) => () => {
      started.push(n);
      gates[n] = deferred();
      return gates[n].promise.then(() => n);
    };
    const all = Promise.all([0, 1, 2, 3].map((n) => limit(task(n))));
    await settle();
    assert.deepEqual(started, [0, 1]);
    gates[1].resolve();
    await settle();
    assert.deepEqual(started, [0, 1, 2]);
    gates[0].resolve();
    gates[2].resolve();
    await settle();
    assert.deepEqual(started, [0, 1, 2, 3]);
    gates[3].resolve();
    assert.deepEqual(await all, [0, 1, 2, 3]);
  });

  it("un'operazione fallita libera il posto e l'errore torna a chi l'ha chiesta", async () => {
    const limit = createConcurrencyLimit(1);
    const failing = limit(async () => {
      throw new Error("boom");
    });
    const next = limit(async () => "ok");
    await assert.rejects(failing, /boom/);
    assert.equal(await next, "ok");
    assert.equal(await limit(async () => "ancora"), "ancora");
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
