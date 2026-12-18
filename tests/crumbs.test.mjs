import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { breadcrumbs } from "../src/lib/crumbs.ts";

const base = {
  view: "workspace",
  workspaceName: "api",
  section: "sessions",
  tasksView: "queue",
  codeTab: "git",
  sessionTitle: "Rifai il login",
};
const labels = (input) => breadcrumbs({ ...base, ...input }).map((c) => c.label);

describe("percorso in cima", () => {
  it("Home e In attesa di te sono un solo pezzo, quello corrente", () => {
    assert.deepEqual(breadcrumbs({ ...base, view: "home" }), [{ label: "Home", target: null }]);
    assert.deepEqual(breadcrumbs({ ...base, view: "inbox" }), [{ label: "In attesa di te", target: null }]);
    assert.deepEqual(labels({ workspaceName: null }), ["Home"]);
    assert.deepEqual(breadcrumbs({ ...base, view: "terminals" }), [{ label: "Terminali", target: null }]);
    assert.deepEqual(labels({ view: "terminals", workspaceName: null }), ["Terminali"]);
  });

  it("sessioni: workspace › Sessioni › titolo, solo l'ultimo non è cliccabile", () => {
    assert.deepEqual(breadcrumbs(base), [
      { label: "api", target: "sessions" },
      { label: "Sessioni", target: "sessions" },
      { label: "Rifai il login", target: null },
    ]);
    assert.deepEqual(labels({ sessionTitle: null }), ["api", "Sessioni"]);
  });

  it("Task: la vista aperta è l'ultimo pezzo", () => {
    assert.deepEqual(breadcrumbs({ ...base, section: "tasks" }), [
      { label: "api", target: "sessions" },
      { label: "Task", target: "tasks" },
      { label: "Coda", target: null },
    ]);
    assert.deepEqual(labels({ section: "tasks", tasksView: "board" }), ["api", "Task", "Bacheca"]);
    assert.deepEqual(labels({ section: "tasks", tasksView: "plan" }), ["api", "Task", "Piano"]);
  });

  it("Codice: Git o File", () => {
    assert.deepEqual(labels({ section: "code" }), ["api", "Codice", "Git"]);
    assert.deepEqual(labels({ section: "code", codeTab: "files" }), ["api", "Codice", "File"]);
    assert.equal(breadcrumbs({ ...base, section: "code" })[1].target, "code");
  });
});
