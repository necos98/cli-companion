import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { workspacesToAlign } from "../src/lib/workspaceDefaults.ts";

const COMMIT = { mode: "commit", parallel: false, merge_method: "squash" };
const PR = { mode: "pr", parallel: true, merge_method: "squash" };
const ws = (id, worker_permission, delivery, extra = {}) => ({ id, worker_permission, delivery, ...extra });
const ids = (list) => list.map((w) => w.id);

describe("workspace da allineare ai predefiniti", () => {
  it("conta chi ha permessi o consegna diversi, archiviati compresi", () => {
    const list = [
      ws("uguale", "bypass", PR),
      ws("permessi", "accept-edits", PR),
      ws("modalita", "bypass", COMMIT),
      ws("worktree", "bypass", { ...PR, parallel: false }),
      ws("merge", "bypass", { ...PR, merge_method: "rebase" }),
      ws("archiviato", "plan", COMMIT, { archived: true }),
    ];
    const defaults = { worker_permission: "bypass", delivery: PR };
    assert.deepEqual(ids(workspacesToAlign(list, defaults)), [
      "permessi",
      "modalita",
      "worktree",
      "merge",
      "archiviato",
    ]);
  });

  it("nessun workspace da cambiare se sono già uguali o se non ce ne sono", () => {
    const defaults = { worker_permission: "accept-edits", delivery: COMMIT };
    assert.deepEqual(workspacesToAlign([ws("a", "accept-edits", COMMIT)], defaults), []);
    assert.deepEqual(workspacesToAlign([], defaults), []);
  });

  it("confronta la consegna normalizzata: senza branch il worktree per task non conta", () => {
    const defaults = { worker_permission: "accept-edits", delivery: { ...COMMIT, parallel: true } };
    assert.deepEqual(workspacesToAlign([ws("a", "accept-edits", COMMIT)], defaults), []);
  });

  it("il metodo di merge conta solo con la PR", () => {
    const list = [ws("a", "accept-edits", { ...COMMIT, merge_method: "rebase" })];
    assert.deepEqual(workspacesToAlign(list, { worker_permission: "accept-edits", delivery: COMMIT }), []);
  });
});
