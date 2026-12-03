import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { attributeCommitsToTasks, scopeOfFilter, taskIdOfCommitRefs, taskIdOfRef } from "../src/lib/gitTaskLinks.ts";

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

  describe("storia filtrata su un branch", () => {
    // `git log task/x` con main avanzato: la punta di main non c'e' e il punto di fork non ha riferimenti.
    const forkedTask = [
      commit("t2", ["t1"], [ref("task/x")]),
      commit("t1", ["m1"]),
      commit("m1", ["m0"]),
      commit("m0"),
    ];

    it("i commit di main sotto il fork non sono del task", () => {
      assert.deepEqual(
        [...attributeCommitsToTasks(forkedTask, { branch: "task/x", ahead: 2 })],
        [
          ["t2", "x"],
          ["t1", "x"],
        ],
      );
    });

    it("scarto ignoto: solo la punta e' del task", () => {
      assert.deepEqual([...attributeCommitsToTasks(forkedTask, { branch: "task/x", ahead: null })], [["t2", "x"]]);
    });

    it("punta del branch filtrato assente: solo le punte dei task", () => {
      assert.deepEqual([...attributeCommitsToTasks(forkedTask, { branch: "task/y", ahead: 2 })], [["t2", "x"]]);
    });

    it("task impilati: lo scarto del branch filtrato ferma anche il task sottostante", () => {
      const commits = [
        commit("y1", ["x2"], [ref("task/y")]),
        commit("x2", ["x1"], [ref("task/x")]),
        commit("x1", ["m1"]),
        commit("m1", ["m0"]),
        commit("m0"),
      ];
      assert.deepEqual(
        [...attributeCommitsToTasks(commits, { branch: "task/y", ahead: 3 })],
        [
          ["y1", "y"],
          ["x2", "x"],
          ["x1", "x"],
        ],
      );
    });

    it("filtro su main: nessun commit senza riferimento va a un task", () => {
      const commits = [commit("m2", ["t1"], [ref("main")]), commit("t1", ["m1"], [ref("task/x")]), commit("m1")];
      assert.deepEqual([...attributeCommitsToTasks(commits, { branch: "main", ahead: 0 })], [["t1", "x"]]);
    });

    it("filtro su un remoto: la punta si trova dal riferimento remoto", () => {
      const commits = [commit("t1", ["m1"], [ref("origin/task/x", "remote")]), commit("m1", ["m0"]), commit("m0")];
      assert.deepEqual([...attributeCommitsToTasks(commits, { branch: "origin/task/x", ahead: 1 })], [["t1", "x"]]);
    });
  });

  it("senza branch di task nessuna attribuzione", () => {
    assert.equal(attributeCommitsToTasks([commit("a", [], [ref("main")])]).size, 0);
    assert.equal(attributeCommitsToTasks([]).size, 0);
  });
});

describe("gitTaskLinks: scopeOfFilter", () => {
  const branch = (name, ahead, is_remote = false) => ({ name, ahead, is_remote });

  it("tutti i branch: nessun limite", () => {
    assert.equal(scopeOfFilter({ kind: "all" }, [branch("task/x", 2)]), undefined);
  });

  it("branch filtrato: il suo scarto, locale o remoto", () => {
    const branches = [branch("task/x", 2), branch("origin/task/x", 5, true)];
    assert.deepEqual(scopeOfFilter({ kind: "branch", name: "task/x" }, branches), { branch: "task/x", ahead: 2 });
    assert.deepEqual(scopeOfFilter({ kind: "branch", name: "origin/task/x" }, branches), {
      branch: "origin/task/x",
      ahead: 5,
    });
  });

  it("branch non letti, sparito o senza scarto: scarto ignoto", () => {
    const unknown = { branch: "task/x", ahead: null };
    assert.deepEqual(scopeOfFilter({ kind: "branch", name: "task/x" }, null), unknown);
    assert.deepEqual(scopeOfFilter({ kind: "branch", name: "task/x" }, [branch("main", 0)]), unknown);
    assert.deepEqual(scopeOfFilter({ kind: "branch", name: "task/x" }, [branch("task/x", null)]), unknown);
  });
});
