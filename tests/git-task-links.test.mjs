import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { attributeCommitsToTasks, taskIdOfCommitRefs, taskIdOfRef } from "../src/lib/gitTaskLinks.ts";

const ref = (name, kind = "branch") => ({ name, kind, is_head: false });
const commit = (hash, parents = [], refs = []) => ({ hash, parents, refs });

describe("gitTaskLinks: taskIdOfRef", () => {
  it("branch locale e remoto di un task", () => {
    assert.equal(taskIdOfRef(ref("task/t-7")), "t-7");
    assert.equal(taskIdOfRef(ref("origin/task/t-7", "remote")), "t-7");
  });

  it("altri riferimenti non sono di un task", () => {
    assert.equal(taskIdOfRef(ref("main")), null);
    assert.equal(taskIdOfRef(ref("origin/main", "remote")), null);
    assert.equal(taskIdOfRef(ref("task/", "branch")), null);
    assert.equal(taskIdOfRef(ref("task/t-7", "tag")), null);
    assert.equal(taskIdOfRef(ref("task/t-7", "head")), null);
    assert.equal(taskIdOfRef(ref("origin", "remote")), null);
  });

  it("il primo riferimento task del commit", () => {
    assert.equal(taskIdOfCommitRefs(commit("a", [], [ref("main"), ref("task/x"), ref("task/y")])), "x");
    assert.equal(taskIdOfCommitRefs(commit("a", [], [ref("main")])), null);
  });
});

describe("gitTaskLinks: attributeCommitsToTasks", () => {
  it("scende sul primo genitore fino alla storia di main", () => {
    const commits = [
      commit("t2", ["t1"], [ref("task/x")]),
      commit("t1", ["m1"]),
      commit("m2", ["m1"], [ref("main")]),
      commit("m1", ["m0"]),
      commit("m0"),
    ];
    assert.deepEqual(
      [...attributeCommitsToTasks(commits)],
      [
        ["t2", "x"],
        ["t1", "x"],
      ],
    );
  });

  it("branch unito in fast-forward: solo la punta e' del task", () => {
    const commits = [commit("t1", ["m1"], [ref("main"), ref("task/x")]), commit("m1", ["m0"]), commit("m0")];
    assert.deepEqual([...attributeCommitsToTasks(commits)], [["t1", "x"]]);
  });

  it("due task sullo stesso ramo: ognuno tiene il commit con il suo riferimento", () => {
    const commits = [
      commit("b", ["a"], [ref("task/second")]),
      commit("a", ["m"], [ref("task/first")]),
      commit("m", [], [ref("main")]),
    ];
    const owner = attributeCommitsToTasks(commits);
    assert.equal(owner.get("b"), "second");
    assert.equal(owner.get("a"), "first");
    assert.equal(owner.has("m"), false);
  });

  it("un remoto di base ferma la discesa come un branch locale", () => {
    const commits = [commit("t1", ["m1"], [ref("task/x")]), commit("m1", [], [ref("origin/main", "remote")])];
    assert.deepEqual([...attributeCommitsToTasks(commits)], [["t1", "x"]]);
  });

  it("genitore fuori dalla pagina caricata: la discesa si ferma senza errori", () => {
    assert.deepEqual([...attributeCommitsToTasks([commit("t1", ["fuori"], [ref("task/x")])])], [["t1", "x"]]);
  });

  it("i tag non contano come storia di base", () => {
    const commits = [commit("t1", ["m1"], [ref("task/x")]), commit("m1", [], [ref("v1", "tag")])];
    assert.deepEqual(
      [...attributeCommitsToTasks(commits)],
      [
        ["t1", "x"],
        ["m1", "x"],
      ],
    );
  });

  it("senza branch di task nessuna attribuzione", () => {
    assert.equal(attributeCommitsToTasks([commit("a", [], [ref("main")])]).size, 0);
    assert.equal(attributeCommitsToTasks([]).size, 0);
  });
});
