import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { buildFileViews, checkoutLabel, resolveView, taskViewLabel } from "../src/lib/fileViews.ts";

const workspace = { kind: "windows", path: "C:\\proj" };
const bots = [{ id: "fixer", name: "Bug Fixer" }];
const task = (id, extra = {}) => ({
  id,
  title: `Task ${id}`,
  status: "running",
  bot: undefined,
  worktree: { path: `C:\\proj\\.worktrees\\${id}`, branch: `task/${id}`, base: "main", setup_done: true },
  ...extra,
});
const build = (extra = {}) => buildFileViews({ workspace, repos: ["."], tasks: [], bots, ...extra });

describe("fileViews: checkout", () => {
  it("la root del workspace e' il checkout principale", () => {
    const [view] = build();
    assert.equal(view.id, "repo:.");
    assert.deepEqual(view.root, { kind: "repo", repo: "." });
    assert.equal(view.label, "Checkout principale");
    assert.equal(view.rootPath, "C:\\proj");
    assert.equal(view.taskId, null);
  });

  it("ogni repository ha il suo checkout, col percorso del sotto-repository", () => {
    const views = build({ repos: [".", "packages/web"] });
    assert.deepEqual(
      views.map((v) => v.label),
      ["Checkout principale", "Checkout: packages/web"],
    );
    assert.equal(views[1].rootPath, "C:\\proj\\packages\\web");
    assert.deepEqual(views[1].root, { kind: "repo", repo: "packages/web" });
  });

  it("in un workspace WSL il percorso usa la barra", () => {
    const [, sub] = build({ workspace: { kind: "wsl", path: "/home/u/p" }, repos: [".", "web"] });
    assert.equal(sub.rootPath, "/home/u/p/web");
  });

  it("l'etichetta del checkout", () => {
    assert.equal(checkoutLabel("."), "Checkout principale");
    assert.equal(checkoutLabel("api"), "Checkout: api");
  });
});

describe("fileViews: worktree dei task", () => {
  it("segue i checkout, in ordine di board, con titolo e nome del Bot", () => {
    const views = build({ tasks: [task("a", { bot: "fixer" }), task("b")] });
    assert.deepEqual(
      views.map((v) => v.id),
      ["repo:.", "task:a", "task:b"],
    );
    assert.equal(views[1].label, "Worktree: Task a (Bug Fixer)");
    assert.equal(views[2].label, "Worktree: Task b");
    assert.deepEqual(views[1].root, { kind: "task", task_id: "a" });
    assert.equal(views[1].rootPath, "C:\\proj\\.worktrees\\a");
    assert.equal(views[1].taskId, "a");
  });

  it("un Bot cancellato si indica col suo id", () => {
    assert.equal(build({ tasks: [task("a", { bot: "gone" })] })[1].label, "Worktree: Task a (gone)");
  });

  it("niente per i task senza worktree o finiti", () => {
    const views = build({
      tasks: [task("a", { worktree: null }), task("b", { status: "done" }), task("c", { status: "failed" })],
    });
    assert.deepEqual(
      views.map((v) => v.id),
      ["repo:.", "task:c"],
    );
  });

  it("l'etichetta del worktree", () => {
    assert.equal(taskViewLabel("Fix", null), "Worktree: Fix");
    assert.equal(taskViewLabel("Fix", "Bot"), "Worktree: Fix (Bot)");
  });
});

describe("fileViews: resolveView", () => {
  const views = build({ tasks: [task("a")] });

  it("trova la vista scelta", () => {
    assert.equal(resolveView(views, "task:a").id, "task:a");
  });

  it("se sparisce ripiega sul primo checkout", () => {
    assert.equal(resolveView(views, "task:gone").id, "repo:.");
    assert.equal(resolveView(views, null).id, "repo:.");
  });

  it("senza viste non c'e' nulla", () => {
    assert.equal(resolveView([], "x"), null);
  });
});
