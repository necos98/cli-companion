import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { buildGitIndex, EMPTY_GIT_INDEX, folderDot, GIT_BADGES, modifiedByAgent, stateOf } from "../src/lib/fileGit.ts";

const change = (path, state) => ({ path, state });

describe("fileGit: stato dei file", () => {
  const index = buildGitIndex([
    change("src/pty/mod.rs", "modified"),
    change("src/pty/tests.rs", "added"),
    change("old.rs", "deleted"),
    change("new_name.rs", "renamed"),
  ]);

  it("ogni percorso ha il suo stato", () => {
    assert.equal(stateOf(index, "src/pty/mod.rs"), "modified");
    assert.equal(stateOf(index, "src/pty/tests.rs"), "added");
    assert.equal(stateOf(index, "old.rs"), "deleted");
    assert.equal(stateOf(index, "new_name.rs"), "renamed");
    assert.equal(stateOf(index, "src/pty/spawn.rs"), null);
  });

  it("senza cambiamenti non c'e' nulla", () => {
    assert.equal(stateOf(EMPTY_GIT_INDEX, "a"), null);
    assert.equal(folderDot(EMPTY_GIT_INDEX, "a"), null);
  });

  it("ha una sigla per ogni stato", () => {
    assert.deepEqual(
      Object.values(GIT_BADGES).map((b) => b.letter),
      ["M", "A", "D", "R", "??", "U"],
    );
  });
});

describe("fileGit: cartelle", () => {
  it("il punto sale a tutti gli antenati e non alle altre cartelle", () => {
    const index = buildGitIndex([change("src/pty/mod.rs", "modified")]);
    assert.equal(folderDot(index, "src/pty"), "modified");
    assert.equal(folderDot(index, "src"), "modified");
    assert.equal(folderDot(index, "docs"), null);
    assert.equal(stateOf(index, "src"), null);
  });

  it("il conflitto vince sugli altri stati, comunque siano ordinati", () => {
    for (const changes of [
      [change("a/x", "modified"), change("a/y", "conflict"), change("a/z", "added")],
      [change("a/y", "conflict"), change("a/x", "modified")],
    ]) {
      assert.equal(folderDot(buildGitIndex(changes), "a"), "conflict");
    }
  });

  it("senza conflitti prevale il piu' grave: modificato, poi rimosso, aggiunto, rinominato, non tracciato", () => {
    assert.equal(folderDot(buildGitIndex([change("a/x", "untracked"), change("a/y", "added")]), "a"), "added");
    assert.equal(folderDot(buildGitIndex([change("a/x", "added"), change("a/y", "deleted")]), "a"), "deleted");
    assert.equal(folderDot(buildGitIndex([change("a/x", "deleted"), change("a/y", "modified")]), "a"), "modified");
    assert.equal(folderDot(buildGitIndex([change("a/x", "untracked"), change("a/y", "renamed")]), "a"), "renamed");
  });

  it("una cartella non tracciata (con la '/') ha il suo stato e lo passa a tutto cio' che contiene", () => {
    const index = buildGitIndex([change("tools/new/", "untracked")]);
    assert.equal(stateOf(index, "tools/new"), "untracked");
    assert.equal(stateOf(index, "tools/new/a.rs"), "untracked");
    assert.equal(stateOf(index, "tools/new/deep/b.rs"), "untracked");
    assert.equal(stateOf(index, "tools/newer"), null);
    assert.equal(stateOf(index, "tools"), null);
    assert.equal(folderDot(index, "tools"), "untracked");
  });

  it("ignora un percorso vuoto", () => {
    assert.deepEqual([...buildGitIndex([change("/", "untracked")]).exact], []);
  });
});

describe("fileGit: modificato dall'agente", () => {
  const task = { kind: "task", task_id: "t1" };
  const repo = { kind: "repo", repo: "." };

  it("vale per modificato, aggiunto e rinominato nel worktree di un task", () => {
    for (const state of ["modified", "added", "renamed"]) assert.equal(modifiedByAgent(task, state), true);
  });

  it("non vale per gli altri stati, ne' senza stato, ne' in un checkout", () => {
    for (const state of ["deleted", "untracked", "conflict", null]) assert.equal(modifiedByAgent(task, state), false);
    assert.equal(modifiedByAgent(repo, "modified"), false);
  });
});
