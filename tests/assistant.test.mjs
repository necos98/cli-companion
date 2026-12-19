import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  QUESTION_MAX,
  WAITING_MAX,
  announcement,
  applyEvent,
  isAnswering,
  phaseText,
  requestOutcome,
  samePlan,
  waitingItems,
} from "../src/lib/assistant.ts";
import { createAssistantStore } from "../src/stores/assistant.ts";

const view = (over = {}) => ({ seq: 0, enabled: true, agent: "Agente", phase: "idle", items: [], ...over });
const answer = (id, over = {}) => ({ kind: "answer", id, text: "", streaming: true, ...over });
const request = (over = {}) => ({
  kind: "request",
  id: "r1",
  request: { title: "Scrivi", recipient: "Panchina", context: null, content: "correggi il login" },
  state: "open",
  outcome: null,
  expires_at: 1,
  ...over,
});

/** Applica i cambiamenti in fila, numerati dal primo non visto. */
const play = (start, changes) =>
  changes.reduce((current, change) => applyEvent(current, { seq: current.seq + 1, change }), start);

describe("conversazione dell'assistente", () => {
  it("la risposta cresce a pezzi e un elemento cambiato prende il posto del precedente", () => {
    const end = play(view(), [
      { kind: "item", item: { kind: "user", id: "1", text: "cosa succede?" } },
      { kind: "phase", phase: "thinking" },
      { kind: "item", item: answer("2") },
      { kind: "text", id: "2", delta: "Tutto " },
      { kind: "text", id: "2", delta: "fermo." },
      { kind: "item", item: answer("2", { text: "Tutto fermo.", streaming: false }) },
      { kind: "phase", phase: "idle" },
    ]);
    assert.equal(end.seq, 7);
    assert.equal(end.phase, "idle");
    assert.deepEqual(end.items, [
      { kind: "user", id: "1", text: "cosa succede?" },
      { kind: "answer", id: "2", text: "Tutto fermo.", streaming: false },
    ]);
  });

  it("una nuova conversazione svuota tutto; un elemento tolto sparisce", () => {
    const start = view({ items: [answer("1"), answer("2")] });
    assert.deepEqual(
      play(start, [{ kind: "dropped", id: "1" }]).items.map((item) => item.id),
      ["2"],
    );
    const reset = play(start, [{ kind: "reset", enabled: false }]);
    assert.deepEqual([reset.enabled, reset.items], [false, []]);
  });

  it("un evento già visto non si ripete; se ne manca uno la vista va riletta", () => {
    const seen = view({ seq: 5, items: [answer("2", { text: "ciao" })] });
    const delta = { kind: "text", id: "2", delta: "!" };
    assert.equal(applyEvent(seen, { seq: 5, change: delta }), seen);
    assert.equal(applyEvent(seen, { seq: 7, change: delta }), null);
  });
});

describe("stato e annunci", () => {
  it("dice cosa fa solo se non lo mostra già la conversazione", () => {
    assert.equal(phaseText(view()), null);
    assert.equal(phaseText(view({ phase: "thinking" })), "Sta pensando…");
    assert.equal(phaseText(view({ phase: "thinking", items: [answer("1")] })), null);
    const action = { kind: "action", id: "1", label: "Legge la coda", state: "running", detail: null };
    assert.equal(phaseText(view({ phase: "thinking", items: [action] })), null);
    assert.equal(phaseText(view({ phase: "thinking", items: [{ ...action, state: "done" }] })), "Sta pensando…");
  });

  it("non si fa un'altra domanda mentre risponde o si ferma", () => {
    assert.deepEqual(["idle", "starting", "thinking", "stopping"].map(isAnswering), [false, false, true, true]);
  });

  it("annuncia la risposta finita e la conferma che aspetta, mai i pezzi", () => {
    assert.equal(announcement([]), "");
    assert.equal(announcement([answer("1", { text: "Tut" })]), "");
    assert.equal(announcement([answer("1", { text: "Tutto fermo.", streaming: false })]), "Tutto fermo.");
    assert.equal(announcement([request()]), "Da confermare. Scrivi: Panchina.");
    // L'esito lo annuncia la scheda della richiesta.
    assert.equal(announcement([request({ state: "failed", outcome: "La sessione è chiusa." })]), "");
  });

  it("ogni esito di una richiesta è diverso, e nessuno passa per fatto se non lo è", () => {
    const states = ["running", "done", "failed", "cancelled", "expired", "outdated"];
    const texts = states.map((state) => requestOutcome({ state, outcome: null }));
    assert.equal(new Set(texts).size, states.length);
    assert.deepEqual(
      texts.filter((text) => text === "Fatto."),
      [texts[1]],
    );
    assert.equal(requestOutcome({ state: "open", outcome: null }), null);
  });
});

describe("ciò che l'interfaccia dice all'assistente", () => {
  const inbox = (id, source, over = {}) => ({
    id,
    workspaceId: "w1",
    label: "Domanda",
    title: "Titolo",
    subtitle: "Dettaglio",
    sessionKey: null,
    taskId: null,
    source,
    ...over,
  });

  it("solo una proposta di task porta l'id da decidere", () => {
    const items = [
      inbox("a", { kind: "task-proposal", proposal: { id: "p1" } }),
      inbox("b", { kind: "settings-proposal", proposal: { id: "p2" } }, { workspaceId: "sparito" }),
      inbox("c", { kind: "question" }, { taskId: "t1", sessionKey: "tab" }),
    ];
    const read = waitingItems(items, [{ id: "w1", name: "Panchina" }]);
    assert.deepEqual(
      read.map((i) => i.proposal_id),
      ["p1", null, null],
    );
    assert.deepEqual(
      read.map((i) => i.workspace),
      ["Panchina", "", "Panchina"],
    );
    assert.deepEqual([read[2].task_id, read[2].session_id, read[2].detail], ["t1", "tab", "Dettaglio"]);
  });

  it("l'elenco ha un limite", () => {
    const items = Array.from({ length: WAITING_MAX + 5 }, (_, i) => inbox(String(i), { kind: "question" }));
    assert.equal(waitingItems(items, []).length, WAITING_MAX);
  });

  it("un avvio cambiato dopo la lettura non è più quello confermato", () => {
    const plan = { launch_id: "bot:1", label: "Intake", takes_message: true };
    assert.equal(samePlan(plan, { ...plan }), true);
    for (const other of [{ launch_id: null }, { label: "Altro" }, { takes_message: false }]) {
      assert.equal(samePlan(plan, { ...plan, ...other }), false);
    }
  });

  it("il limite della domanda è quello del backend", () => {
    const rust = readFileSync(new URL("../src-tauri/src/assistant/service.rs", import.meta.url), "utf8");
    const max = /QUESTION_MAX[^=]*=\s*([\d_]+)/.exec(rust);
    assert.ok(max, "QUESTION_MAX non trovato");
    assert.equal(Number(max[1].replaceAll("_", "")), QUESTION_MAX);
  });
});

describe("archivio dell'assistente", () => {
  const phase = (seq, value) => ({ seq, change: { kind: "phase", phase: value } });

  it("un buco negli eventi chiede una rilettura, che vale solo se è abbastanza recente", () => {
    const store = createAssistantStore();
    store.viewLoaded(view({ seq: 3 }));
    store.eventReceived(phase(5, "thinking"));
    assert.equal(store.getState().stale, true);

    store.viewLoaded(view({ seq: 4 }));
    assert.equal(store.getState().stale, true);

    store.viewLoaded(view({ seq: 5, phase: "thinking" }));
    assert.equal(store.getState().stale, false);
    assert.equal(store.getState().view.phase, "thinking");
  });

  it("una lettura arrivata tardi non riporta indietro la conversazione", () => {
    const store = createAssistantStore();
    store.viewLoaded(view({ seq: 1 }));
    store.eventReceived(phase(2, "thinking"));
    store.viewLoaded(view({ seq: 1 }));
    assert.equal(store.getState().view.phase, "thinking");
  });

  it("prima della lettura gli eventi non costruiscono una vista a metà", () => {
    const store = createAssistantStore();
    store.eventReceived(phase(4, "thinking"));
    assert.deepEqual([store.getState().view, store.getState().stale], [null, false]);
    store.viewLoaded(view({ seq: 3 }));
    assert.equal(store.getState().stale, true);
  });

  it("la domanda scritta resta chiudendo il pannello", () => {
    const store = createAssistantStore();
    store.setOpen(true);
    store.setDraft("metti in pausa");
    store.setOpen(false);
    assert.equal(store.getState().draft, "metti in pausa");
  });
});
