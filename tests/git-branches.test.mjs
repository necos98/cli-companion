import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  aheadBehindLabel,
  ALL_BRANCHES_FILTER,
  ALL_BRANCHES_VALUE,
  filterFromValue,
  filterValue,
  groupBranches,
  logFilterOptions,
} from "../src/lib/gitBranches.ts";

const branch = (name, extra = {}) => ({
  name,
  is_remote: false,
  is_head: false,
  upstream: null,
  ahead: null,
  behind: null,
  last_commit_date: 0,
  task_id: null,
  worktree_path: null,
  ...extra,
});
const names = (list) => list.map((b) => b.name);

describe("gitBranches: groupBranches", () => {
  const all = [
    branch("develop", { last_commit_date: 50 }),
    branch("main", { last_commit_date: 10 }),
    branch("feature", { is_head: true, last_commit_date: 5 }),
    branch("task/old", { task_id: "old", last_commit_date: 1 }),
    branch("task/new", { task_id: "new", last_commit_date: 9 }),
    branch("origin/main", { is_remote: true, last_commit_date: 3 }),
    branch("origin/dev", { is_remote: true, last_commit_date: 4 }),
  ];

  it("tre gruppi: principali, agenti, remoti", () => {
    const groups = groupBranches(all, "main");
    assert.deepEqual(names(groups.main), ["main", "feature", "develop"], "base, poi il checkout, poi i piu' recenti");
    assert.deepEqual(names(groups.agents), ["task/new", "task/old"]);
    assert.deepEqual(names(groups.remotes), ["origin/dev", "origin/main"]);
  });

  it("senza branch base si ordina per HEAD e data", () => {
    assert.deepEqual(names(groupBranches(all, null).main), ["feature", "develop", "main"]);
  });

  it("niente branch: gruppi vuoti; l'input non cambia", () => {
    assert.deepEqual(groupBranches([], null), { main: [], agents: [], remotes: [] });
    const input = [branch("b", { last_commit_date: 1 }), branch("a", { last_commit_date: 2 })];
    groupBranches(input, null);
    assert.deepEqual(names(input), ["b", "a"]);
  });

  it("a parita' di data l'ordine e' alfabetico", () => {
    assert.deepEqual(names(groupBranches([branch("b"), branch("a")], null).main), ["a", "b"]);
  });
});

describe("gitBranches: filtro della storia", () => {
  const groups = groupBranches(
    [branch("main"), branch("task/x", { task_id: "x" }), branch("origin/main", { is_remote: true })],
    "main",
  );

  it("voci: tutti, principali, agenti (senza prefisso), remoti", () => {
    assert.deepEqual(
      logFilterOptions(groups, ALL_BRANCHES_FILTER).map((o) => [o.value, o.label]),
      [
        [ALL_BRANCHES_VALUE, "Tutti i branch"],
        ["main", "main"],
        ["task/x", "x"],
        ["origin/main", "origin/main"],
      ],
    );
  });

  it("un filtro su un branch sparito resta tra le voci, una volta sola", () => {
    const options = logFilterOptions(groups, { kind: "branch", name: "task/gone" });
    assert.equal(options.at(-1).value, "task/gone");
    const present = logFilterOptions(groups, { kind: "branch", name: "main" });
    assert.equal(present.filter((o) => o.value === "main").length, 1);
  });

  it("valore e filtro si convertono nei due sensi", () => {
    assert.equal(filterValue(ALL_BRANCHES_FILTER), ALL_BRANCHES_VALUE);
    assert.equal(filterValue({ kind: "branch", name: "main" }), "main");
    assert.deepEqual(filterFromValue(ALL_BRANCHES_VALUE), { kind: "all" });
    assert.deepEqual(filterFromValue("main"), { kind: "branch", name: "main" });
  });
});

describe("gitBranches: aheadBehindLabel", () => {
  it("avanti e indietro, solo quando non sono zero", () => {
    assert.equal(aheadBehindLabel({ ahead: 2, behind: 0 }), "↑2");
    assert.equal(aheadBehindLabel({ ahead: 0, behind: 3 }), "↓3");
    assert.equal(aheadBehindLabel({ ahead: 2, behind: 3 }), "↑2 ↓3");
  });

  it("zero o non calcolabile: niente", () => {
    assert.equal(aheadBehindLabel({ ahead: 0, behind: 0 }), null);
    assert.equal(aheadBehindLabel({ ahead: null, behind: null }), null);
    assert.equal(aheadBehindLabel({ ahead: null, behind: 1 }), "↓1");
  });
});
