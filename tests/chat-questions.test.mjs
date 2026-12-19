// Le domande nella chat: bozza, cosa manca per inviare, risposta per il backend, stato in
// parole, e la domanda di un worker. Piu' l'archivio delle bozze.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  answerText,
  answerableQuestion,
  canAnswerQuestion,
  chooseNothing,
  chooseOption,
  chooseOther,
  draftReply,
  fieldDraft,
  hasNewQuestion,
  hasTerminalQuestion,
  missingField,
  proposedAnnouncement,
  proposedHeading,
  questionAnnouncement,
  questionHeading,
  questionOutcome,
  workerAnnouncement,
  workerQuestion,
  workerQuestionRequest,
} from "../src/lib/chatQuestions.ts";
import { createQuestionDraftsStore, draftKey } from "../src/stores/questionDrafts.ts";

const option = (value, label = value) => ({ value, label, description: null, preview: null });
const choice = (key, over = {}, input = {}) => ({
  key,
  title: null,
  prompt: `Domanda ${key}`,
  input: {
    kind: "choice",
    options: [option("a", "Alfa"), option("b", "Beta")],
    multiple: false,
    free_text: true,
    ...input,
  },
  required: true,
  secret: false,
  initial: null,
  ...over,
});
const text = (key, over = {}) => ({
  ...choice(key, over),
  input: { kind: "text", min_length: null, max_length: null, format: null },
});
const ask = (fields, over = {}) => ({ ask: "questions", call: null, source: null, body: null, fields, ...over });
const item = (request, state = { kind: "open" }) => ({ kind: "question", id: "q1", request, state });
const YES = { permission_reply: true, question_reply: true, interrupt: true };

const EMPTY = fieldDraft({}, choice("x"));

describe("bozza di una risposta", () => {
  it("scelta singola: un'opzione o il testo, e il testo scritto resta per chi torna indietro", () => {
    const field = choice("x");
    const other = { ...chooseOther(field, chooseOption(field, EMPTY, "a")), text: "Gamma" };
    assert.deepEqual([other.selected, other.other], [[], true]);
    const back = chooseOption(field, other, "b");
    assert.deepEqual(back, { selected: ["b"], other: false, text: "Gamma" });
    assert.deepEqual(draftReply(ask([field]), { x: back }).answers, [{ key: "x", selected: ["b"], text: null }]);
  });

  it("scelta multipla: si aggiunge, si toglie, e il testo si somma alle opzioni", () => {
    const field = choice("x", {}, { multiple: true });
    const two = chooseOption(field, chooseOption(field, EMPTY, "a"), "b");
    assert.deepEqual(two.selected, ["a", "b"]);
    const mixed = { ...chooseOther(field, chooseOption(field, two, "a")), text: "Gamma" };
    assert.deepEqual(draftReply(ask([field]), { x: mixed }).answers, [{ key: "x", selected: ["b"], text: "Gamma" }]);
    assert.equal(chooseOther(field, mixed).other, false);
  });

  it("parte dal valore proposto dall'agente e un campo facoltativo si puo' svuotare", () => {
    const field = choice("x", { initial: "b", required: false });
    assert.deepEqual(fieldDraft({}, field).selected, ["b"]);
    assert.equal(fieldDraft({}, text("t", { initial: "ciao" })).text, "ciao");
    const form = ask([field], { ask: "form" });
    const draft = { x: chooseNothing(fieldDraft({}, field)) };
    assert.equal(missingField(form, draft), null);
    assert.deepEqual(draftReply(form, draft), { kind: "answer", answers: [] });
  });

  it("una chiave scelta dall'agente non pesca un membro di Object", () => {
    for (const key of ["constructor", "__proto__", "toString"]) {
      assert.deepEqual(fieldDraft({}, text(key)), { selected: [], other: false, text: "" });
    }
  });
});

describe("cosa manca per inviare", () => {
  it("ogni domanda vuole una risposta: si indica la prima che manca", () => {
    const request = ask([choice("x"), choice("y")]);
    assert.equal(missingField(request, {}).key, "x");
    const one = { x: chooseOption(request.fields[0], EMPTY, "a") };
    assert.equal(missingField(request, one).key, "y");
    assert.equal(missingField(request, { ...one, y: chooseOption(request.fields[1], EMPTY, "b") }), null);
  });

  it("un testo libero scelto ma vuoto manca, anche in un campo facoltativo", () => {
    const field = choice("x", { required: false });
    assert.equal(missingField(ask([field], { ask: "form" }), { x: { ...EMPTY, other: true, text: "  " } }).key, "x");
  });

  it("un campo facoltativo di un modulo si puo' lasciare vuoto, uno obbligatorio no", () => {
    const form = ask([text("a", { required: false }), text("b")], { ask: "form" });
    assert.equal(missingField(form, {}).key, "b");
  });
});

describe("la scheda di una domanda", () => {
  it("si risponde solo a una domanda aperta e se l'agente lo permette", () => {
    const open = item(ask([choice("x")]));
    assert.equal(canAnswerQuestion(open, YES), true);
    assert.equal(canAnswerQuestion(open, { ...YES, question_reply: false }), false);
    assert.equal(canAnswerQuestion(open, null), false);
    const closed = ["in-terminal", "expired"].map((kind) => item(open.request, { kind }));
    assert.equal(answerableQuestion(closed, YES), null);
    assert.equal(answerableQuestion([...closed, open], YES), open);
  });

  it("una domanda lasciata al terminale aspetta solo nell'ultimo scambio", () => {
    const state = (...items) => [items.map((i) => i.id), Object.fromEntries(items.map((i) => [i.id, i]))];
    const left = { ...item(ask([choice("x")]), { kind: "in-terminal" }), id: "q" };
    const other = (kind) => ({ kind, id: kind });
    assert.equal(hasTerminalQuestion(...state(other("user"), left)), true);
    assert.equal(hasTerminalQuestion(...state(left, other("tool"), other("notice"))), true);
    assert.equal(hasTerminalQuestion(...state(left, other("turn-end"))), false);
    assert.equal(hasTerminalQuestion(...state(left, other("user"))), false);
    assert.equal(hasTerminalQuestion(...state({ ...left, state: { kind: "expired" } })), false);
    assert.equal(hasTerminalQuestion([], {}), false);
  });

  it("l'intestazione e l'annuncio dicono cosa si chiede, in breve", () => {
    assert.equal(questionHeading(ask([choice("x")])), "Domanda");
    assert.equal(questionHeading(ask([choice("x"), choice("y")])), "2 domande");
    assert.equal(questionHeading(ask([], { ask: "plan", body: "# Piano" })), "Piano da approvare");
    assert.equal(questionHeading(ask([], { ask: "plan", body: "# Piano" }), true), "Piano");
    assert.equal(questionHeading(ask([], { ask: "form", source: "server" })), "Richiesta di server");
    assert.equal(
      questionAnnouncement(ask([], { ask: "plan", body: "# Piano" })),
      "L'agente aspetta una risposta. Piano da approvare.",
    );
    const long = questionAnnouncement(ask([choice("x", { prompt: "p".repeat(5000) })]));
    assert.ok(long.length < 250 && long.endsWith("…"));
    assert.ok(workerAnnouncement({ text: "p".repeat(2000) }).length < 250);
  });

  it("chiusa, dice com'e' finita e cosa si e' risposto", () => {
    const request = ask([choice("x")]);
    const answer = { key: "x", selected: ["a"], text: "altro" };
    assert.equal(answerText(request.fields[0], answer), "Alfa · altro");
    assert.equal(answerText(request.fields[0], undefined), "Nessuna risposta");
    const outcome = (r, state) => questionOutcome(item(r, state));
    const replied = (r, reply) => outcome(r, { kind: "answered", reply });
    assert.equal(outcome(request, { kind: "open" }), null);
    assert.equal(outcome(request, { kind: "in-terminal" }), "Da rispondere nel terminale");
    assert.equal(replied(request, { kind: "answer", answers: [answer] }), "Risposta inviata");
    const plan = ask([], { ask: "plan" });
    assert.equal(replied(plan, { kind: "answer", answers: [] }), "Piano approvato");
    assert.equal(replied(plan, { kind: "decline", note: "no" }), "Rimandato indietro");
    const form = ask([], { ask: "form" });
    assert.equal(replied(form, { kind: "decline", note: null }), "Rifiutata");
    assert.equal(replied(form, { kind: "cancel" }), "Annullata");
  });

  it("il valore di un campo segreto non si mostra mai", () => {
    const field = text("pw", { secret: true });
    assert.doesNotMatch(answerText(field, { key: "pw", selected: [], text: "hunter2" }), /hunter2/);
  });
});

describe("domanda di un worker", () => {
  const question = { id: "q-1-1", attempt: 1, text: "Quale?", options: ["Uno", "Due"], asked_at: 1 };
  const task = (over) => ({ id: "t", session: "tab", status: "running", question, ...over });

  it("e' quella del task in corso nel tab", () => {
    assert.equal(workerQuestion([task({ session: "altro" }), task()], "tab").question, question);
    assert.equal(workerQuestion([task({ session: "altro" })], "tab"), null);
    assert.equal(workerQuestion([task({ status: "failed" })], "tab"), null);
    assert.equal(workerQuestion([task({ question: undefined })], "tab"), null);
  });

  it("nella chat che ha proposto il task si contano, e l'annuncio dice in breve di quale task e'", () => {
    assert.equal(proposedHeading(1), "1 domanda di un worker");
    assert.equal(proposedHeading(2), "2 domande dei worker");
    assert.equal(
      proposedAnnouncement({ task: task({ title: "Login" }), question }),
      "Il worker di «Login» aspetta una risposta: Quale?",
    );
    const long = { task: task({ title: "t".repeat(2000) }), question: { ...question, text: "p".repeat(2000) } };
    assert.ok(proposedAnnouncement(long).length < 400);
  });

  it("e' nuova se prima non c'era: un altro task, o un'altra domanda dello stesso", () => {
    const asking = (id, questionId) => ({ task: task({ id }), question: { ...question, id: questionId } });
    const first = asking("a", "q-1-1");
    assert.equal(hasNewQuestion([first], [asking("a", "q-1-1")]), false);
    assert.equal(hasNewQuestion([first, asking("b", "q-1-1")], [first]), false);
    assert.equal(hasNewQuestion([first], [first, asking("b", "q-1-1")]), true);
    assert.equal(hasNewQuestion([first], [asking("a", "q-1-2")]), true);
  });

  it("si risponde con un'opzione suggerita, che arriva con il suo testo, o scrivendo", () => {
    const request = workerQuestionRequest(question);
    const [field] = request.fields;
    const reply = draftReply(request, { [field.key]: chooseOption(field, EMPTY, "1") });
    assert.equal(answerText(field, reply.answers[0]), "Due");
    const written = draftReply(request, { [field.key]: { ...chooseOther(field, EMPTY), text: "Tre" } });
    assert.equal(answerText(field, written.answers[0]), "Tre");
    assert.equal(workerQuestionRequest({ text: "Come?" }).fields[0].input.kind, "text");
  });
});

describe("archivio delle bozze", () => {
  it("una bozza per domanda, dimenticata con l'invio o con il suo tab", () => {
    const store = createQuestionDraftsStore();
    const draft = { x: EMPTY };
    store.write(draftKey("tab", "1"), draft);
    store.write(draftKey("tab", "2"), draft);
    store.write(draftKey("tab2", "1"), draft);
    store.forget(draftKey("tab", "1"));
    assert.deepEqual(Object.keys(store.getState()), [draftKey("tab", "2"), draftKey("tab2", "1")]);
    store.forgetScope("tab");
    assert.deepEqual(Object.keys(store.getState()), [draftKey("tab2", "1")]);
    const before = store.getState();
    store.forget("mai vista");
    assert.equal(store.getState(), before, "nessun ridisegno se non cambia nulla");
  });
});
