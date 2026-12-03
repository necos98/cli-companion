import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { RECENT_DONE_LIMIT, deliveryOutcome, recentDone, taskSummary } from "../src/lib/taskSummary.ts";

const DAY = 86_400_000;
const NOW = new Date(2026, 5, 15, 14, 30).getTime();
const MIDNIGHT = new Date(2026, 5, 15).getTime();

const task = (id, status, extra = {}) => ({
  id,
  title: `T ${id}`,
  status,
  attention: false,
  waiting_on: [],
  blocked_by: [],
  finished_at: null,
  updated_at: 0,
  report: null,
  ...extra,
});
const board = (tasks, extra = {}) => ({
  tasks,
  proposals: [],
  settings_proposals: [],
  max_parallel: 3,
  delivery: { mode: "local_merge", parallel: true },
  ...extra,
});

describe("taskSummary", () => {
  it("conta in corso, in coda, proposte e fatti di oggi", () => {
    const b = board(
      [
        task("r1", "running"),
        task("r2", "running"),
        task("q1", "queued"),
        task("d1", "done", { finished_at: NOW - 1000 }),
        task("d2", "done", { finished_at: MIDNIGHT }),
        task("d3", "done", { finished_at: MIDNIGHT - 1 }),
        task("f1", "failed"),
      ],
      { proposals: [{ id: "p" }], settings_proposals: [{ id: "s" }] },
    );
    assert.deepEqual(taskSummary(b, NOW), { running: 2, maxParallel: 3, queued: 1, proposals: 2, doneToday: 2 });
  });

  it("il limite si mostra solo con la consegna parallela", () => {
    const serial = board([], { delivery: { mode: "commit", parallel: false } });
    assert.equal(taskSummary(serial, NOW).maxParallel, null);
    assert.equal(taskSummary(board([], { delivery: undefined }), NOW).maxParallel, null);
  });

  it("un task fatto senza finished_at conta dall'ultimo aggiornamento", () => {
    const b = board([task("d", "done", { updated_at: NOW - 5 })]);
    assert.equal(taskSummary(b, NOW).doneToday, 1);
  });

  it("board vuota: tutto a zero", () => {
    assert.deepEqual(taskSummary(board([]), NOW), {
      running: 0,
      maxParallel: 3,
      queued: 0,
      proposals: 0,
      doneToday: 0,
    });
  });
});

describe("recentDone", () => {
  it("prende gli ultimi, dal piu' recente, e conta quelli della settimana", () => {
    const done = [1, 2, 3, 4, 5].map((n) => task(`d${n}`, "done", { finished_at: NOW - n * 1000 }));
    const old = task("old", "done", { finished_at: NOW - 30 * DAY });
    const result = recentDone(board([old, ...done.reverse(), task("r", "running")]), NOW);
    assert.equal(result.total, 5);
    assert.equal(result.items.length, RECENT_DONE_LIMIT);
    assert.deepEqual(
      result.items.map((t) => t.id),
      ["d1", "d2", "d3"],
    );
  });

  it("senza fatti: vuoto", () => {
    assert.deepEqual(recentDone(board([task("q", "queued")]), NOW), { total: 0, items: [] });
  });
});

describe("deliveryOutcome", () => {
  const withReport = (report) => ({ report });

  it("PR col numero e il link", () => {
    const out = deliveryOutcome(withReport({ pr_url: "https://github.com/o/r/pull/42", commit: "abc" }), "pr");
    assert.deepEqual(out, { label: "PR #42", url: "https://github.com/o/r/pull/42" });
  });

  it("PR con un indirizzo senza numero: solo 'PR'", () => {
    assert.deepEqual(deliveryOutcome(withReport({ pr_url: "https://example.com/x" }), "pr"), {
      label: "PR",
      url: "https://example.com/x",
    });
  });

  it("un indirizzo che non e' http(s) non e' un link", () => {
    assert.equal(deliveryOutcome(withReport({ pr_url: "javascript:alert(1)" }), "pr"), null);
  });

  it("commit: dipende dalla modalita' di consegna", () => {
    const merged = withReport({ commit: "abc" });
    assert.equal(deliveryOutcome(merged, "local_merge").label, "unito");
    assert.equal(deliveryOutcome(merged, "push").label, "pubblicato");
    assert.equal(deliveryOutcome(merged, "commit").label, "commit");
    assert.equal(deliveryOutcome(merged, undefined).label, "commit");
    assert.equal(deliveryOutcome(merged, "local_merge").url, null);
  });

  it("senza PR ne' commit: nessun esito", () => {
    assert.equal(deliveryOutcome(withReport({ summary: "x" }), "local_merge"), null);
    assert.equal(deliveryOutcome(withReport(null), "local_merge"), null);
  });
});
