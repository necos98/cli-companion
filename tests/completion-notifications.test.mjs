import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  chooseCompletions,
  completedScopes,
  completionKey,
  newlySucceeded,
  taskSucceeded,
} from "../src/lib/completionNotifications.ts";

const enabled = { group: true, goal: true, milestone: true, sound: true };
const task = (id, status, extra = {}) => ({ id, status, created_at: 20, goal: "g1", report: null, ...extra });
const proposal = (extra = {}) => ({
  id: "p1",
  title: "Gruppo",
  kind: "task",
  decision: "accepted",
  decided_at: 20,
  task_ids: ["t1", "t2"],
  archived_task_ids: [],
  archived_unsuccessful_task_ids: [],
  ...extra,
});
const board = (tasks, ...proposal_history) => ({ workspace_id: "ws1", tasks, proposal_history });
const goal = (extra = {}) => ({
  id: "g1",
  title: "Obiettivo",
  state: "open",
  milestone: "m1",
  completions: [],
  unsuccessful_tasks: [],
  ...extra,
});
const project = (...goals) => ({
  enabled: true,
  goals,
  history: [],
  milestones: [{ id: "m1", title: "Milestone", state: "frozen" }],
});

describe("notifiche di completamento", () => {
  it("annuncia solo il gruppo accettato quando anche il suo ultimo task è riuscito", () => {
    const finished = board([task("t1", "done"), task("t2", "done")], proposal());
    assert.deepEqual(
      completedScopes(finished, undefined, new Set(["t2"])).map((item) => item.id),
      ["p1"],
    );
    for (const decision of ["discarded", "pending"]) {
      const skipped = { ...finished, proposal_history: [proposal({ decision })] };
      assert.deepEqual(completedScopes(skipped, undefined, new Set(["t2"])), []);
    }
    for (const status of ["running", "queued", "standby", "failed"]) {
      const blocked = board([task("t1", status), task("t2", "done")], proposal());
      assert.deepEqual(completedScopes(blocked, undefined, new Set(["t2"])), []);
    }
  });

  it("conta solo i membri originali e conserva i completamenti archiviati", () => {
    const triggers = new Set(["t2"]);
    const reused = task("t1", "done", { created_at: 21 });
    const live = task("t2", "done");
    assert.deepEqual(completedScopes(board([reused, live], proposal()), undefined, triggers), []);
    const archived = proposal({ archived_task_ids: ["t1"] });
    assert.equal(completedScopes(board([live], archived), undefined, triggers).length, 1);
    const obsolete = proposal({ archived_task_ids: ["t1", "t2"] });
    assert.deepEqual(completedScopes(board([reused], obsolete), undefined, new Set(["t1"])), []);
  });

  it("non equipara agli esiti positivi una revisione con problemi o un report fallito", () => {
    assert.equal(taskSucceeded(task("t1", "done", { report: { status: "completed", verdict: "issues" } })), false);
    assert.equal(taskSucceeded(task("t1", "done", { report: { status: "failed" } })), false);
    assert.equal(taskSucceeded(task("t1", "done", { report: { status: "completed", verdict: "passed" } })), true);
  });

  it("richiede successo per tutti i task di un obiettivo, anche dopo l'archiviazione di un fallimento", () => {
    const latest = board([task("t2", "done")]);
    const triggers = new Set(["t2"]);
    assert.deepEqual(completedScopes(latest, project(goal({ unsuccessful_tasks: ["t1"] })), triggers), []);
    const older = task("t1", "failed");
    assert.deepEqual(completedScopes(board([older, ...latest.tasks]), project(goal()), triggers), []);
    assert.deepEqual(completedScopes(latest, project(goal({ state: "dropped" })), triggers), []);
  });

  it("sceglie una sola notifica per lo stesso completamento e rispetta gli interruttori", () => {
    const latest = board([task("t1", "done"), task("t2", "done")], proposal());
    const triggers = new Set(["t2"]);
    const entries = completedScopes(latest, project(goal()), triggers);
    assert.deepEqual(
      entries.map((entry) => entry.kind),
      ["milestone", "goal", "group"],
    );
    assert.deepEqual(
      chooseCompletions(entries, triggers, enabled).map((entry) => entry.kind),
      ["milestone"],
    );
    assert.deepEqual(
      chooseCompletions(entries, triggers, { ...enabled, goal: false, milestone: false, sound: false }).map(
        (entry) => entry.kind,
      ),
      ["group"],
    );
    const unfinishedGoal = goal({ id: "g2" });
    const remaining = completedScopes(latest, project(goal(), unfinishedGoal), triggers);
    assert.deepEqual(
      remaining.map((entry) => entry.kind),
      ["goal", "group"],
    );
  });

  it("usa il primo snapshot come riferimento e riconosce nuovi task nello stesso obiettivo", () => {
    const old = board([task("t1", "done"), task("t2", "running", { created_at: 25 })]);
    const next = board([task("t1", "done"), task("t2", "done", { created_at: 25 })]);
    assert.deepEqual(newlySucceeded(undefined, next), []);
    assert.deepEqual(newlySucceeded(next, next), []);
    assert.deepEqual(
      newlySucceeded(old, next).map((item) => item.id),
      ["t2"],
    );
    const original = completedScopes(board([old.tasks[0]]), project(goal()), new Set(["t1"]));
    const reopened = completedScopes(next, project(goal()), new Set(["t2"]));
    assert.notEqual(completionKey(original[0]), completionKey(reopened[0]));
    assert.equal(completionKey(reopened[0]), completionKey({ ...reopened[0], taskIds: ["t2", "t1"] }));
  });
});
