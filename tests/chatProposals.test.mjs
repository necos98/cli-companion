import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  chatTimeline,
  projectProposalSummary,
  proposalNeedsReview,
  proposalTaskProgress,
  proposedQuestions,
  sessionProposals,
} from "../src/lib/chatProposals.ts";

const taskProposal = (id, tab = "chat") => ({
  id,
  source_tab: tab,
  created_at: 5,
  tasks: [{ id: "task", title: "Lavoro" }],
});

const record = (over = {}) => ({
  id: "p-5-1",
  kind: "task",
  source_tab: "chat",
  title: "Lavoro",
  decision: "accepted",
  created_at: 5,
  decided_at: 8,
  task_ids: ["a"],
  archived_task_ids: [],
  archived_unsuccessful_task_ids: [],
  proposed_task_count: 1,
  standby: false,
  ...over,
});

const board = (over = {}) => ({
  workspace_id: "ws",
  tasks: [],
  proposals: [],
  settings_proposals: [],
  proposal_history: [],
  ...over,
});

const planProposal = (operations) => ({
  id: "pp-6-1",
  source_tab: "chat",
  created_at: 6,
  reason: "Nuovo piano",
  operations,
});

describe("proposte in chat", () => {
  it("usa solo la sessione d'origine e sostituisce la proposta con la decisione", () => {
    const local = taskProposal("p-5-1");
    const elsewhere = taskProposal("p-5-2", "another");
    const pending = sessionProposals("chat", board({ proposals: [local, elsewhere] }));
    assert.deepEqual(
      pending.map((item) => item.id),
      ["p-5-1"],
    );
    assert.equal(pending[0].pending.title, "Lavoro");

    const decided = record();
    const updated = sessionProposals("chat", board({ proposal_history: [decided], proposals: [elsewhere] }));
    assert.deepEqual(updated, [{ id: local.id, createdAt: local.created_at, history: decided }]);
  });

  it("accanto allo strumento inserisce una sola scheda usando l'id restituito", () => {
    const activity = {
      kind: "activity",
      key: "act",
      tools: [
        {
          name: "mcp__cli_companion__propose_tasks",
          output: '{"proposal":"p-5-10","status":"pending"}',
        },
      ],
    };
    const assistant = { kind: "assistant", key: "reply" };
    const proposals = sessionProposals(
      "chat",
      board({
        proposals: [taskProposal("p-5-1"), taskProposal("p-5-10")],
      }),
    );
    const timeline = chatTimeline([activity, assistant], proposals);
    assert.deepEqual(
      timeline.map((item) => item.key),
      ["act", "proposal:p-5-10", "reply", "proposal:p-5-1"],
    );
  });

  it("raggruppa le nuove voci del piano e manda le operazioni sensibili al dettaglio", () => {
    const operations = [
      { op: "create_milestone" },
      { op: "create_goal" },
      { op: "create_goal" },
      { op: "remove_goal" },
    ];
    const proposal = planProposal(operations);
    const plan = { workspace_id: "ws", proposals: [proposal] };
    const [item] = sessionProposals("chat", board(), plan, true);
    assert.equal(projectProposalSummary(proposal), "1 milestone · 2 obiettivi · 1 altra modifica");
    assert.equal(proposalNeedsReview(item.pending), true);
    assert.deepEqual(sessionProposals("chat", board(), plan, false), []);
  });

  it("richiede di rivedere le impostazioni sensibili", () => {
    const [item] = sessionProposals(
      "chat",
      board({
        settings_proposals: [{ id: "s-5-1", source_tab: "chat", reason: "Permessi", sensitive: ["worker_permission"] }],
      }),
    );
    assert.equal(proposalNeedsReview(item.pending), true);
  });

  it("segue accettati e archivio, ignorando gli id riusati", () => {
    const accepted = record({
      task_ids: ["a", "b", "c", "d", "e"],
      archived_task_ids: ["c"],
      archived_unsuccessful_task_ids: ["d"],
    });
    const tasks = [
      { id: "a", created_at: 8, status: "done" },
      { id: "b", created_at: 8, status: "done", report: { verdict: "issues" } },
      { id: "e", created_at: 9, status: "done" },
    ];
    assert.deepEqual(proposalTaskProgress(accepted, tasks), {
      total: 5,
      successful: 2,
      unsuccessful: 2,
      missing: 1,
      visible: tasks.slice(0, 2),
    });
  });
});

describe("domande dei worker nati dalle proposte di una chat", () => {
  const asking = (id, over = {}, askedAt = 20) => ({
    id,
    title: `Task ${id}`,
    created_at: 8,
    status: "running",
    session: `worker-${id}`,
    question: { id: "q-1-1", attempt: 1, text: "Quale?", asked_at: askedAt },
    ...over,
  });
  const ids = (tabId, tasks, history = [record()]) =>
    proposedQuestions(tabId, board({ tasks, proposal_history: history })).map(({ task }) => task.id);

  it("compaiono nella chat che ha proposto il task, e solo lì", () => {
    const task = asking("a");
    const found = proposedQuestions("chat", board({ tasks: [task], proposal_history: [record()] }));
    assert.deepEqual(found, [{ task, question: task.question }]);
    assert.deepEqual(ids("another", [task]), []);
    assert.deepEqual(ids("chat", [task], []), []);
  });

  it("non contano un id riusato, un task fuori dalla proposta, una proposta scartata o non di task", () => {
    assert.deepEqual(ids("chat", [asking("a", { created_at: 9 })]), []);
    assert.deepEqual(ids("chat", [asking("b")]), []);
    assert.deepEqual(ids("chat", [asking("a")], [record({ decision: "discarded" })]), []);
    assert.deepEqual(ids("chat", [asking("a")], [record({ kind: "settings" })]), []);
  });

  it("aspetta solo un task in corso con una domanda in sospeso", () => {
    for (const status of ["queued", "standby", "done", "failed"]) {
      assert.deepEqual(ids("chat", [asking("a", { status })]), [], status);
    }
    assert.deepEqual(ids("chat", [asking("a", { question: undefined })]), []);
  });

  it("sono in ordine dalla più vecchia, anche da proposte diverse", () => {
    const history = [record({ task_ids: ["a", "b"] }), record({ id: "p-5-2", decided_at: 9, task_ids: ["c"] })];
    const tasks = [asking("a", {}, 30), asking("b", {}, 10), asking("c", { created_at: 9 }, 20)];
    assert.deepEqual(ids("chat", tasks, history), ["b", "c", "a"]);
  });

  it("quella del worker del tab stesso resta alla sua scheda", () => {
    const history = [record({ task_ids: ["a", "b"] })];
    assert.deepEqual(ids("chat", [asking("a", { session: "chat" }), asking("b")], history), ["b"]);
  });
});
