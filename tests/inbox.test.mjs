import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  attentionInfo,
  filterInbox,
  inboxAgo,
  inboxCountByWorkspace,
  inboxItems,
  sameInbox,
} from "../src/lib/inbox.ts";

const task = (id, over = {}) => ({
  id,
  title: `Task ${id}`,
  status: "queued",
  attention: false,
  worker_status: null,
  session: null,
  blocked_by: [],
  last_report: null,
  note: null,
  report: null,
  fail_reason: null,
  created_at: 1,
  updated_at: 100,
  started_at: null,
  finished_at: null,
  ...over,
});
const board = (over = {}) => ({ tasks: [], proposals: [], settings_proposals: [], ...over });
const proposal = (id, over = {}) => ({
  id,
  source_tab: "t",
  created_at: 50,
  tasks: [{ id: "n1", title: "Nuovo" }],
  ...over,
});
const settingsProposal = (id, over = {}) => ({
  id,
  source_tab: "t",
  created_at: 60,
  reason: "Serve un worktree per task\nperché…",
  patch: {},
  current: {},
  sensitive: [],
  ...over,
});
const projectProposal = (id, over = {}) => ({
  id,
  author: { kind: "pm" },
  reason: "Nuova milestone",
  operations: [{}, {}],
  created_at: 70,
  ...over,
});

const input = (over = {}) => ({
  workspaces: [{ id: "w1" }, { id: "w2", project_enabled: true }],
  boards: {},
  projectProposals: {},
  sessions: [],
  isTabOpen: () => true,
  ...over,
});

describe("inboxItems: fonti", () => {
  it("vuoto senza nulla che aspetti", () => {
    assert.deepEqual(inboxItems(input()), []);
    assert.deepEqual(inboxItems(input({ boards: { w1: board({ tasks: [task("1")] }) } })), []);
  });

  it("domanda di un worker: si apre la sessione, non si risponde da qui", () => {
    const t = task("7", {
      status: "running",
      session: "tab-7",
      question: { id: "q-1-1", attempt: 1, text: "Quale branch?\ndettagli", asked_at: 30 },
    });
    const [item] = inboxItems(input({ boards: { w1: board({ tasks: [t] }) } }));
    assert.equal(item.kind, "question");
    assert.equal(item.label, "Domanda");
    assert.equal(item.title, "#7 Task 7");
    assert.equal(item.subtitle, "Quale branch?");
    assert.equal(item.at, 30);
    assert.equal(item.action, "open-session");
    assert.equal(item.actionLabel, "Apri la sessione");
    assert.equal(item.sessionKey, "tab-7");
    assert.equal(item.tone, "wait");
    assert.equal(item.workspaceId, "w1");
  });

  it("permesso e attesa di un worker: Vai alla sessione; senza tab aperto, il task", () => {
    const perm = task("1", { status: "running", attention: true, worker_status: "needs_input", session: "s1" });
    const idle = task("2", { status: "running", attention: true, worker_status: "idle", session: "gone" });
    const items = inboxItems(input({ boards: { w1: board({ tasks: [perm, idle] }) }, isTabOpen: (k) => k === "s1" }));
    assert.deepEqual(
      items.map((i) => [i.kind, i.label, i.actionLabel, i.sessionKey]),
      [
        ["permission", "Permesso", "Vai alla sessione", "s1"],
        ["waiting", "Aspetta te", "Apri il task", null],
      ],
    );
    assert.equal(items[1].action, "open-task");
  });

  it("terminale dell'utente che aspetta una risposta; i worker contano già dal task", () => {
    const items = inboxItems(
      input({
        sessions: [
          { key: "a", workspaceId: "w1", label: "claude", waiting: true, worker: false },
          { key: "b", workspaceId: "w1", label: "vim", waiting: false, worker: false },
          { key: "wk", workspaceId: "w1", label: "#3", waiting: true, worker: true },
        ],
      }),
    );
    assert.deepEqual(
      items.map((i) => [i.kind, i.title, i.sessionKey, i.actionLabel]),
      [["session", "claude", "a", "Vai alla sessione"]],
    );
  });

  it("task fallito: Riprova, motivo e task bloccati", () => {
    const failed = task("4", { status: "failed", note: "test rossi", finished_at: 90 });
    const blocked = task("5", { blocked_by: ["4"] });
    const [item] = inboxItems(input({ boards: { w1: board({ tasks: [failed, blocked] }) } }));
    assert.equal(item.kind, "failed");
    assert.equal(item.tone, "err");
    assert.equal(item.action, "retry");
    assert.equal(item.actionLabel, "Riprova");
    assert.match(item.subtitle, /test rossi/);
    assert.match(item.subtitle, /blocca 1 task/);
    assert.equal(item.at, 90);
  });

  it("task fallito: blocca anche i task in stand-by che ne dipendono", () => {
    const failed = task("4", { status: "failed", finished_at: 90 });
    const queued = task("5", { blocked_by: ["4"] });
    const held = task("6", { status: "standby", blocked_by: ["4"] });
    const [item] = inboxItems(input({ boards: { w1: board({ tasks: [failed, queued, held] }) } }));
    assert.match(item.subtitle, /blocca 2 task/);
  });

  it("un task in stand-by non è una voce: aspetta il rilascio, non una decisione", () => {
    const held = task("6", { status: "standby" });
    assert.deepEqual(inboxItems(input({ boards: { w1: board({ tasks: [held] }) } })), []);
  });

  it("proposte di task, di impostazioni e di Piano si decidono qui", () => {
    const items = inboxItems(
      input({
        boards: {
          w1: board({
            tasks: [task("9", { title: "Origine" })],
            proposals: [
              proposal("p1"),
              proposal("p2", { source_task: "9", tasks: [{ title: "A" }, { title: "B" }], created_at: 55 }),
            ],
            settings_proposals: [settingsProposal("s1")],
          }),
        },
        projectProposals: { w1: [projectProposal("x")], w2: [projectProposal("pp")] },
      }),
    );
    assert.deepEqual(
      items.map((i) => [i.kind, i.title, i.subtitle, i.actionLabel]),
      [
        ["task-proposal", "Nuovo", "Dalla sessione", "Rivedi"],
        ["task-proposal", "2 task da aggiungere alla coda", "Dal revisore di Origine", "Rivedi"],
        ["settings-proposal", "Modifica delle impostazioni del workspace", "Serve un worktree per task", "Rivedi"],
        ["project-proposal", "Nuova milestone", "2 operazioni proposte", "Rivedi"],
      ],
      "il Piano di w1 è spento: la sua proposta non conta",
    );
    assert.equal(items[3].workspaceId, "w2");
  });
});

describe("inboxItems: ordine", () => {
  it("prima chi aspetta in una sessione, poi le proposte, poi i fallimenti; i più vecchi prima", () => {
    const items = inboxItems(
      input({
        boards: {
          w1: board({
            tasks: [
              task("f", { status: "failed", finished_at: 1 }),
              task("q", { status: "running", session: "s", question: { text: "?", asked_at: 40 } }),
            ],
            proposals: [proposal("p", { created_at: 5 })],
          }),
          w2: board({
            tasks: [task("q2", { status: "running", session: "s2", question: { text: "?", asked_at: 20 } })],
          }),
        },
        sessions: [{ key: "t", workspaceId: "w2", label: "shell", waiting: true, worker: false }],
      }),
    );
    assert.deepEqual(
      items.map((i) => i.id),
      ["question:w2:q2", "question:w1:q", "session:w2:t", "task-proposal:w1:p", "failed:w1:f"],
    );
  });
});

describe("inbox: contatori, filtro, tempo", () => {
  const items = inboxItems(
    input({
      boards: { w1: board({ proposals: [proposal("a"), proposal("b")] }), w2: board({ proposals: [proposal("c")] }) },
    }),
  );

  it("conta per workspace", () => {
    assert.deepEqual(inboxCountByWorkspace(items), { w1: 2, w2: 1 });
    assert.deepEqual(inboxCountByWorkspace([]), {});
  });

  it("filtra per workspace; null = tutte (stesso array)", () => {
    assert.equal(filterInbox(items, null), items);
    assert.deepEqual(
      filterInbox(items, "w2").map((i) => i.id),
      ["task-proposal:w2:c"],
    );
  });

  it("da quanto aspetta", () => {
    assert.equal(inboxAgo(null, 1000), "");
    assert.equal(inboxAgo(1000, 30_000), "ora");
    assert.equal(inboxAgo(0, 12 * 60_000), "12m fa");
  });

  it("sameInbox confronta per valore visibile e per fonte", () => {
    const again = inboxItems(
      input({
        boards: { w1: board({ proposals: [proposal("a"), proposal("b")] }), w2: board({ proposals: [proposal("c")] }) },
      }),
    );
    assert.ok(!sameInbox(items, again), "proposte ricreate: la card deve vedere quelle nuove");
    assert.ok(sameInbox(items, [...items]));
    assert.ok(!sameInbox(items, items.slice(1)));
  });
});

describe("attentionInfo", () => {
  it("domanda: il testo e le risposte suggerite", () => {
    const info = attentionInfo({
      question: { text: "  Quale branch?  ", options: ["main", "dev"] },
      worker_status: "awaiting_answer",
      last_report: "ignorato",
    });
    assert.deepEqual(info, { label: "DOMANDA", text: "Quale branch?", options: ["main", "dev"] });
  });

  it("domanda senza opzioni né testo", () => {
    const info = attentionInfo({ question: { text: "  " }, worker_status: null, last_report: null });
    assert.deepEqual(info, { label: "DOMANDA", text: null, options: [] });
  });

  it("needs_input: permesso, con l'ultimo report se c'è", () => {
    const info = attentionInfo({ worker_status: "needs_input", last_report: "Bash: cargo test" });
    assert.deepEqual(info, { label: "PERMESSO", text: "Bash: cargo test", options: [] });
  });

  it("worker fermo: in attesa, senza report non c'è testo", () => {
    const info = attentionInfo({ worker_status: "idle", last_report: null });
    assert.deepEqual(info, { label: "IN ATTESA", text: null, options: [] });
  });

  it("accorcia un report lungo", () => {
    const info = attentionInfo({ worker_status: "needs_input", last_report: "x".repeat(500) });
    assert.ok(info.text.length <= 160);
    assert.ok(info.text.endsWith("…"));
  });
});
