import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  acceptLabel,
  allTaskIds,
  decisionTaskIds,
  reconcileProposalSelection,
  selectedTaskIds,
  toggleProposalTask,
} from "../src/lib/proposalSelection.ts";

const task = (id, depends_on = []) => ({ id, depends_on });
// a <- b <- c, d indipendente, e dipende da un task gia' in coda.
const tasks = [task("a"), task("b", ["a"]), task("c", ["b"]), task("d"), task("e", ["queued"])];

describe("proposalSelection", () => {
  it("starts with every task selected", () => {
    assert.deepEqual([...allTaskIds(tasks)], ["a", "b", "c", "d", "e"]);
  });

  it("checking a task also checks its dependencies, transitively", () => {
    const next = toggleProposalTask(tasks, new Set(["d"]), "c", true);
    assert.deepEqual(selectedTaskIds(tasks, next), ["a", "b", "c", "d"]);
  });

  it("unchecking a task also unchecks its dependents, transitively", () => {
    const next = toggleProposalTask(tasks, allTaskIds(tasks), "a", false);
    assert.deepEqual(selectedTaskIds(tasks, next), ["d", "e"]);
  });

  it("unchecking a leaf leaves its dependencies selected", () => {
    const next = toggleProposalTask(tasks, allTaskIds(tasks), "c", false);
    assert.deepEqual(selectedTaskIds(tasks, next), ["a", "b", "d", "e"]);
  });

  it("ignores dependencies on tasks outside the proposal", () => {
    const next = toggleProposalTask(tasks, new Set(), "e", true);
    assert.deepEqual(selectedTaskIds(tasks, next), ["e"]);
  });

  it("survives a dependency cycle", () => {
    const loop = [task("x", ["y"]), task("y", ["x"])];
    assert.deepEqual(selectedTaskIds(loop, toggleProposalTask(loop, new Set(), "x", true)), ["x", "y"]);
    assert.deepEqual(selectedTaskIds(loop, toggleProposalTask(loop, allTaskIds(loop), "y", false)), []);
  });

  it("does not mutate the selection it is given and ignores unknown ids", () => {
    const selected = new Set(["a"]);
    toggleProposalTask(tasks, selected, "b", true);
    assert.deepEqual([...selected], ["a"]);
    assert.deepEqual([...toggleProposalTask(tasks, selected, "zzz", true)], ["a"]);
  });

  it("lists the selected ids in proposal order", () => {
    assert.deepEqual(selectedTaskIds(tasks, new Set(["d", "a"])), ["a", "d"]);
  });
});

describe("reconcileProposalSelection", () => {
  const before = [task("a"), task("b", ["a"]), task("c")];

  it("selects the tasks the update adds", () => {
    const after = [...before, task("d")];
    const next = reconcileProposalSelection(before, after, allTaskIds(before));
    assert.deepEqual(selectedTaskIds(after, next), ["a", "b", "c", "d"]);
    assert.equal(decisionTaskIds(after, next), undefined);
  });

  it("keeps the user's choices on the tasks that stay", () => {
    const after = [...before, task("d")];
    const next = reconcileProposalSelection(before, after, new Set(["a"]));
    assert.deepEqual(selectedTaskIds(after, next), ["a", "d"]);
  });

  it("drops the tasks the update removes", () => {
    const after = [task("a"), task("b", ["a"])];
    const next = reconcileProposalSelection(before, after, new Set(["a", "c"]));
    assert.deepEqual([...next], ["a"]);
  });

  it("selects a dependency added to a selected task, even one the user had unchecked", () => {
    const after = [task("a"), task("b", ["a", "c"]), task("c")];
    const next = reconcileProposalSelection(before, after, new Set(["a", "b"]));
    assert.deepEqual(selectedTaskIds(after, next), ["a", "b", "c"]);
  });

  it("selects a new task that a selected task now depends on, transitively", () => {
    const after = [task("a"), task("b", ["a", "d"]), task("c"), task("d", ["c"])];
    const next = reconcileProposalSelection(before, after, new Set(["a", "b"]));
    assert.deepEqual(selectedTaskIds(after, next), ["a", "b", "c", "d"]);
  });

  it("is a no-op when the tasks did not change", () => {
    const next = reconcileProposalSelection(before, before, new Set(["a", "c"]));
    assert.deepEqual(selectedTaskIds(before, next), ["a", "c"]);
  });
});

describe("decisionTaskIds", () => {
  it("every task selected: no list", () => {
    assert.equal(decisionTaskIds(tasks, allTaskIds(tasks)), undefined);
  });
  it("a part: the selected ids in proposal order", () => {
    assert.deepEqual(decisionTaskIds(tasks, new Set(["d", "a"])), ["a", "d"]);
  });
  it("ignores selected ids that are no longer in the proposal", () => {
    assert.equal(decisionTaskIds([task("a")], new Set(["a", "gone"])), undefined);
  });
});

describe("acceptLabel", () => {
  it("tutti i task: solo Accetta", () => {
    assert.equal(acceptLabel(5, 5), "Accetta");
  });
  it("una parte: Accetta N di M", () => {
    assert.equal(acceptLabel(4, 5), "Accetta 4 di 5");
    assert.equal(acceptLabel(0, 2), "Accetta 0 di 2");
  });
});
