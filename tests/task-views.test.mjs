import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_TASKS_VIEW,
  TASKS_VIEWS,
  acceptsDrop,
  dragIntent,
  isTasksView,
  kanbanColumnOf,
  kanbanColumns,
  kanbanMeta,
  proposalsToAccept,
  reorderTarget,
} from "../src/lib/taskViews.ts";
import { NO_FILTER } from "../src/lib/taskQueue.ts";
import {
  buildPatch,
  dependencyOptions,
  findCreatedTask,
  formFromTask,
  hasErrors,
  isMultiRepo,
  repoOptions,
  repoValue,
  validateTaskForm,
} from "../src/lib/taskForm.ts";

const DAY = 86_400_000;
const NOW = 100 * DAY;

const task = (id, over = {}) => ({
  id,
  title: `Task ${id}`,
  task: `spec ${id}`,
  depends_on: [],
  agent: "claude-code",
  status: "queued",
  attempts: 0,
  created_at: 1,
  updated_at: 1,
  waiting_on: [],
  blocked_by: [],
  attention: false,
  ...over,
});

describe("kanban", () => {
  const tasks = [
    task("q1"),
    task("q2", { title: "Importa dati" }),
    task("r1", { status: "running", started_at: NOW - 60_000 }),
    task("d-new", { status: "done", finished_at: NOW - DAY }),
    task("d-newer", { status: "done", finished_at: NOW - 1000 }),
    task("d-old", { status: "done", finished_at: NOW - 10 * DAY }),
    task("f1", { status: "failed", updated_at: 5 }),
    task("f2", { status: "failed", updated_at: 9 }),
  ];
  it("colonne: coda in ordine, fatti degli ultimi 7 giorni dal più recente, falliti dal più recente", () => {
    const c = kanbanColumns(tasks, NOW);
    assert.deepEqual(
      c.queued.map((t) => t.id),
      ["q1", "q2"],
    );
    assert.deepEqual(
      c.running.map((t) => t.id),
      ["r1"],
    );
    assert.deepEqual(
      c.done.map((t) => t.id),
      ["d-newer", "d-new"],
    );
    assert.equal(c.doneOlder, 1);
    assert.deepEqual(
      c.failed.map((t) => t.id),
      ["f2", "f1"],
    );
  });
  it("lo stand-by sta in Da fare, dopo la coda che parte", () => {
    const withStandby = [task("s1", { status: "standby" }), ...tasks];
    assert.deepEqual(
      kanbanColumns(withStandby, NOW).queued.map((t) => t.id),
      ["q1", "q2", "s1"],
    );
    assert.equal(kanbanColumnOf("standby"), "queued");
    assert.equal(kanbanColumnOf("failed"), "failed");
  });
  it("trascinare: il backend dice se si riordina, si riprova o niente", () => {
    assert.equal(dragIntent({ can_reorder: true, allowed_actions: ["to_top", "delete"] }), "reorder");
    assert.equal(dragIntent({ can_reorder: false, allowed_actions: ["retry", "mark_done"] }), "retry");
    assert.equal(dragIntent({ can_reorder: false, allowed_actions: ["stop"] }), null);
    assert.equal(dragIntent({ can_reorder: false, allowed_actions: [] }), null);
    // La regola non dipende dallo stato: vale quanto dichiarato dal backend.
    assert.equal(dragIntent({ status: "done", can_reorder: true, allowed_actions: [] }), "reorder");
  });
  it("drop: solo la colonna Da fare accetta, e solo un task trascinabile", () => {
    assert.equal(acceptsDrop("reorder", "queued"), true);
    assert.equal(acceptsDrop("retry", "queued"), true);
    assert.equal(acceptsDrop(null, "queued"), false);
    assert.equal(acceptsDrop("retry", "failed"), false);
    assert.equal(acceptsDrop("reorder", "running"), false);
  });
  it("riordino: prima / dopo un altro, in fondo, nessun cambiamento", () => {
    const q = ["a", "b", "c", "d"];
    assert.deepEqual(reorderTarget(q, "d", "b", false), { beforeId: "b" });
    assert.equal(reorderTarget(q, "a", "b", false), null);
    assert.deepEqual(reorderTarget(q, "a", "b", true), { beforeId: "c" });
    assert.equal(reorderTarget(q, "b", "a", true), null);
    assert.deepEqual(reorderTarget(q, "a", "c", true), { beforeId: "d" });
    assert.deepEqual(reorderTarget(q, "a", "d", true), { beforeId: null });
    assert.deepEqual(reorderTarget(q, "a", null, true), { beforeId: null });
    assert.equal(reorderTarget(q, "d", null, true), null);
    assert.equal(reorderTarget(q, "b", "b", false), null);
    assert.deepEqual(reorderTarget(q, "b", "a", false), { beforeId: "a" });
    assert.equal(reorderTarget(q, "x", "a", false), null);
  });
  it("meta: modello, tempo o esito", () => {
    assert.deepEqual(kanbanMeta(task("a", { model: "opus" }), NOW), ["opus"]);
    assert.deepEqual(kanbanMeta(task("a", { attempts: 1 }), NOW), ["tentativo 2"]);
    assert.deepEqual(kanbanMeta(task("a", { status: "standby", attempts: 1 }), NOW), ["tentativo 2"]);
    assert.deepEqual(
      kanbanMeta(task("a", { status: "running", model: "sonnet", started_at: NOW - 12 * 60_000 }), NOW),
      ["sonnet", "12m"],
    );
    assert.deepEqual(kanbanMeta(task("a", { status: "done", finished_at: NOW - 2 * 3_600_000 }), NOW), ["2 h fa"]);
    assert.deepEqual(kanbanMeta(task("a", { status: "failed", attempts: 1, updated_at: NOW - 5 * 60_000 }), NOW), [
      "tentativo 1",
      "aggiornato 5 min fa",
    ]);
  });
});

describe("colonna Da accettare", () => {
  const spec = (id, over = {}) => ({ id, title: id, task: "", depends_on: [], repo: null, kind: "work", ...over });
  const proposal = (id, created_at, tasks) => ({ id, source_tab: "tab", created_at, tasks });
  const root = proposal("root", 30, [spec("r1")]);
  const mixed = proposal("mixed", 10, [spec("m1", { repo: "api" }), spec("m2", { repo: "web", kind: "review" })]);
  const web = proposal("web", 20, [spec("w1", { repo: "web" })]);
  const all = [root, mixed, web];
  const summary = (proposals, filter) => {
    const shown = proposalsToAccept(proposals, { ...NO_FILTER, ...filter });
    return [shown.proposals.map((p) => p.id), shown.taskCount];
  };

  it("nessuna proposta: niente da mostrare", () => {
    assert.deepEqual(summary([], {}), [[], 0]);
    assert.deepEqual(summary([], { repo: "api" }), [[], 0]);
  });
  it("più proposte: dalla più vecchia, contando i task e senza riordinare la board", () => {
    assert.deepEqual(summary(all, {}), [["mixed", "web", "root"], 4]);
    assert.deepEqual(
      all.map((p) => p.id),
      ["root", "mixed", "web"],
    );
  });
  it("filtro per repository; la root vale anche se scritta '.' o vuota", () => {
    assert.deepEqual(summary(all, { repo: "web" }), [["mixed", "web"], 3]);
    const roots = [
      root,
      proposal("dot", 40, [spec("d", { repo: "." })]),
      proposal("empty", 50, [spec("e", { repo: "" })]),
    ];
    assert.deepEqual(summary([...roots, web], { repo: "." }), [["root", "dot", "empty"], 3]);
  });
  it("filtro per tipo", () => {
    assert.deepEqual(summary(all, { kind: "review" }), [["mixed"], 2]);
    assert.deepEqual(summary(all, { kind: "plan" }), [[], 0]);
  });
  it("una proposta che passa il filtro solo in parte resta intera", () => {
    const { proposals, taskCount } = proposalsToAccept(all, { repo: "api", kind: null });
    assert.deepEqual(proposals, [mixed]);
    assert.equal(taskCount, 2);
  });
  it("repository e tipo devono valere per lo stesso task", () => {
    assert.deepEqual(summary(all, { repo: "web", kind: "review" }), [["mixed"], 2]);
    assert.deepEqual(summary(all, { repo: "api", kind: "review" }), [[], 0]);
  });
});

describe("form task", () => {
  it("validazione", () => {
    assert.equal(
      hasErrors(validateTaskForm({ title: "x", task: "y", model: "", depends_on: [], kind: "work" })),
      false,
    );
    const e = validateTaskForm({ title: "  ", task: "", model: "no good!", depends_on: [], kind: "work" });
    assert.ok(e.title && e.task && e.model);
    assert.ok(validateTaskForm({ title: "x".repeat(81), task: "y", model: "", depends_on: [], kind: "work" }).title);
  });
  it("dipendenze: niente Fatti, niente se stesso, niente cicli", () => {
    const ts = [
      task("a"),
      task("b", { depends_on: ["a"] }),
      task("c", { depends_on: ["b"] }),
      task("d"),
      task("e", { status: "done" }),
    ];
    assert.deepEqual(
      dependencyOptions(ts, null).map((t) => t.id),
      ["a", "b", "c", "d"],
    );
    // Per "a": b e c dipendono da lui (anche indirettamente).
    assert.deepEqual(
      dependencyOptions(ts, "a").map((t) => t.id),
      ["d"],
    );
    assert.deepEqual(
      dependencyOptions(ts, "c").map((t) => t.id),
      ["a", "b", "d"],
    );
    // Un Fatto già selezionato resta disponibile per essere tolto.
    assert.deepEqual(
      dependencyOptions(ts, "d", ["e"]).map((t) => t.id),
      ["a", "b", "c", "e"],
    );
  });
  it("repository", () => {
    assert.deepEqual(repoOptions([{ repo: "web" }, { repo: null }], ["api", "."]), [".", "api", "web"]);
    assert.equal(isMultiRepo(["."]), false);
    assert.equal(isMultiRepo([".", "api"]), true);
    assert.equal(repoValue("."), null);
    assert.equal(repoValue("api"), "api");
  });
  it("patch: solo i campi cambiati", () => {
    const t = task("a", { depends_on: ["x", "y"], model: "opus", repo: "api" });
    const same = formFromTask(t);
    assert.deepEqual(buildPatch(t, same, true), {});
    assert.deepEqual(buildPatch(t, { ...same, title: " Nuovo ", depends_on: ["y", "x"] }, true), { title: "Nuovo" });
    assert.deepEqual(buildPatch(t, { ...same, depends_on: ["x"], model: "", repo: "." }, true), {
      depends_on: ["x"],
      model: null,
      repo: null,
    });
    // Senza repo modificabile il repo non entra nella patch.
    assert.deepEqual(buildPatch(t, { ...same, repo: "." }, false), {});
  });
  it("task appena creato", () => {
    const board = {
      tasks: [
        task("old", { title: "Stesso", created_at: 5 }),
        task("stesso-2", { title: "Stesso", created_at: 9 }),
        task("other", { title: "Altro", created_at: 20 }),
      ],
    };
    assert.equal(findCreatedTask(board, "Stesso", new Set(["old", "other"]))?.id, "stesso-2");
    assert.equal(findCreatedTask(board, "Stesso", new Set(["old", "stesso-2", "other"]))?.id, "stesso-2");
    assert.equal(findCreatedTask(board, "Inesistente", new Set()), null);
  });
});

describe("viste della sezione Task", () => {
  it("Coda, Bacheca e Piano, nell'ordine; la Coda è quella predefinita", () => {
    assert.deepEqual(
      TASKS_VIEWS.map((v) => [v.value, v.label]),
      [
        ["queue", "Coda"],
        ["board", "Bacheca"],
        ["plan", "Piano"],
      ],
    );
    assert.equal(DEFAULT_TASKS_VIEW, "queue");
  });

  it("una vista sconosciuta (anche delle versioni precedenti) non vale", () => {
    assert.equal(isTasksView("board"), true);
    assert.equal(isTasksView("kanban"), false);
    assert.equal(isTasksView("project"), false);
    assert.equal(isTasksView(undefined), false);
  });
});
