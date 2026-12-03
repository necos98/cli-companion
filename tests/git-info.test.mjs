import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  NOT_A_REPO_TEXT,
  branchLabelOf,
  gitLine,
  sameBranchLabel,
  shortBranchName,
  terminalBranch,
  worktreeBranchOf,
} from "../src/lib/gitInfo.ts";

const status = (extra = {}) => ({
  is_repo: true,
  branch: "main",
  detached: false,
  head: "abc1234",
  upstream: "origin/main",
  ahead: 0,
  behind: 0,
  changed: 0,
  ...extra,
});
const kinds = (line) => line.chips.map((c) => c.kind);

describe("gitInfo: branchLabelOf", () => {
  it("branch corrente", () => {
    assert.equal(branchLabelOf(status()).name, "main");
  });
  it("HEAD staccato: hash breve e tooltip che lo dice", () => {
    const label = branchLabelOf(status({ branch: null, detached: true }));
    assert.equal(label.name, "abc1234");
    assert.match(label.title, /staccato/);
  });
  it("cartella non git, stato non letto o nulla di leggibile: nessuna etichetta", () => {
    assert.equal(branchLabelOf(undefined), null);
    assert.equal(branchLabelOf(status({ is_repo: false, branch: null })), null);
    assert.equal(branchLabelOf(status({ branch: null, detached: false })), null);
    assert.equal(branchLabelOf(status({ branch: null, detached: true, head: null })), null);
  });
});

describe("gitInfo: gitLine", () => {
  it("stato non ancora letto: niente", () => {
    assert.equal(gitLine(undefined, null, false), null);
  });

  it("cartella non git", () => {
    assert.deepEqual(gitLine(status({ is_repo: false }), 3, false), { kind: "not-a-repo" });
    assert.equal(NOT_A_REPO_TEXT, "non è un repository git");
  });

  it("solo il branch quando è tutto pulito", () => {
    const line = gitLine(status(), null, false);
    assert.deepEqual(kinds(line), ["branch"]);
    assert.equal(line.chips[0].text, "⎇ main");
  });

  it("↑a ↓b solo con un upstream e almeno uno dei due maggiore di zero", () => {
    assert.deepEqual(kinds(gitLine(status({ ahead: 2 }), null, false)), ["branch", "sync"]);
    assert.equal(gitLine(status({ ahead: 2, behind: 0 }), null, false).chips[1].text, "↑2 ↓0");
    assert.equal(gitLine(status({ behind: 3 }), null, false).chips[1].text, "↑0 ↓3");
    // Nessun upstream: lo scarto non esiste, anche se i numeri fossero diversi da zero.
    assert.deepEqual(kinds(gitLine(status({ upstream: null, ahead: 4 }), null, false)), ["branch"]);
    assert.deepEqual(kinds(gitLine(status({ ahead: 0, behind: 0 }), null, false)), ["branch"]);
  });

  it("modifiche: singolare, plurale e assenza", () => {
    assert.equal(gitLine(status({ changed: 1 }), null, false).chips[1].text, "● 1 modifica");
    assert.equal(gitLine(status({ changed: 3 }), null, false).chips[1].text, "● 3 modifiche");
    assert.deepEqual(kinds(gitLine(status({ changed: 0 }), null, false)), ["branch"]);
  });

  it("pull request: solo se ce ne sono; gh non disponibile (null) o non ancora letto non dà chip", () => {
    assert.equal(gitLine(status(), 2, false).chips[1].text, "⇄ 2 PR");
    assert.deepEqual(kinds(gitLine(status(), 0, false)), ["branch"]);
    assert.deepEqual(kinds(gitLine(status(), null, false)), ["branch"]);
    assert.deepEqual(kinds(gitLine(status(), undefined, false)), ["branch"]);
  });

  it("ordine completo: branch, scarto, modifiche, PR", () => {
    assert.deepEqual(kinds(gitLine(status({ ahead: 1, changed: 2 }), 1, false)), ["branch", "sync", "dirty", "pr"]);
  });

  it("riga compressa: solo branch e pallino delle modifiche", () => {
    const line = gitLine(status({ ahead: 1, behind: 1, changed: 2 }), 5, true);
    assert.deepEqual(kinds(line), ["branch", "dirty"]);
    assert.equal(line.chips[1].text, "●");
    // Il numero resta per chi legge con lo screen reader e nel tooltip.
    assert.match(line.chips[1].screenReader, /2 modifiche/);
    assert.match(line.chips[1].title, /2/);
  });

  it("ogni chip ha tooltip e testo per lo screen reader", () => {
    const line = gitLine(status({ ahead: 1, behind: 2, changed: 1 }), 1, false);
    for (const chip of line.chips) {
      assert.ok(chip.title.length > 0, chip.kind);
      assert.ok(chip.screenReader.length > 0, chip.kind);
    }
    assert.match(line.chips[1].title, /origin\/main/);
    assert.equal(line.chips[3].screenReader, "1 pull request aperta");
  });

  it("HEAD staccato: il chip mostra il commit", () => {
    const line = gitLine(status({ branch: null, detached: true }), null, false);
    assert.equal(line.chips[0].text, "⎇ abc1234");
  });

  it("repository senza branch né HEAD leggibili: nessun chip del branch, ma le modifiche restano", () => {
    const line = gitLine(status({ branch: null, changed: 2 }), null, false);
    assert.deepEqual(kinds(line), ["dirty"]);
  });
});

describe("gitInfo: branch dei terminali", () => {
  const tasks = [
    { session: "t1", worktree: { branch: "task/fix-pty-resize" } },
    { session: "t2", worktree: null },
    { session: null, worktree: { branch: "task/queued" } },
  ];

  it("worktreeBranchOf: il task con quella sessione e un worktree", () => {
    assert.equal(worktreeBranchOf(tasks, "t1"), "task/fix-pty-resize");
    assert.equal(worktreeBranchOf(tasks, "t2"), null);
    assert.equal(worktreeBranchOf(tasks, "altro"), null);
    assert.equal(worktreeBranchOf([], "t1"), null);
  });

  it("worker con worktree: branch del task; altrimenti quello del checkout principale", () => {
    assert.equal(terminalBranch("task/x", status()).name, "task/x");
    assert.equal(terminalBranch(null, status()).name, "main");
    assert.equal(terminalBranch(undefined, status({ branch: "dev" })).name, "dev");
  });

  it("cartella non git o stato non letto: nessun branch", () => {
    assert.equal(terminalBranch(null, status({ is_repo: false, branch: null })), null);
    assert.equal(terminalBranch(null, undefined), null);
  });

  it("shortBranchName toglie solo il prefisso task/", () => {
    assert.equal(shortBranchName("task/fix-pty-resize"), "fix-pty-resize");
    assert.equal(shortBranchName("feature/task/x"), "feature/task/x");
    assert.equal(shortBranchName("task/"), "task/");
    assert.equal(shortBranchName("main"), "main");
  });

  it("sameBranchLabel", () => {
    const a = { name: "x", title: "t" };
    assert.ok(sameBranchLabel(null, null));
    assert.ok(sameBranchLabel(a, { ...a }));
    assert.ok(!sameBranchLabel(a, null));
    assert.ok(!sameBranchLabel(a, { name: "y", title: "t" }));
  });
});
