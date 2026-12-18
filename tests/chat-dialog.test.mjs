// La chat e i dialoghi dell'agente: finche' uno e' aperto non si invia, il motivo si vede e c'e'
// sempre una via d'uscita. I tre casi del difetto, dagli eventi del backend al composer.
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { awaitsTerminalAnswer } from "../src/lib/chat.ts";
import { composerState } from "../src/lib/chatComposer.ts";
import { dialogState } from "../src/lib/chatDialog.ts";
import { hasAnswerablePermission } from "../src/lib/chatFormat.ts";
import { hasTerminalQuestion } from "../src/lib/chatQuestions.ts";
import { EMPTY_CHAT, applyChatEvent } from "../src/lib/chatState.ts";
import { createRuntimeStore } from "../src/stores/tabRuntime.ts";
import { createTerminalPeekStore, isAnswering, peekOf } from "../src/stores/terminalPeek.ts";

const TERMINAL = { permission_reply: true, question_reply: true, interrupt: true, types_in_terminal: true };
const DIRECT = { ...TERMINAL, types_in_terminal: false };

const card = (state) => ({
  kind: "permission",
  id: "p1",
  tool: "Bash",
  summary: "ls",
  resources: [],
  options: ["once", "reject"],
  state: { kind: state },
});
const text = { kind: "assistant", id: "a1", text: "intanto", streaming: false, truncated: false };

/** Un tab con la sua chat: gli stessi passaggi della vista, senza React. */
function session(features = TERMINAL) {
  const runtime = createRuntimeStore();
  const peeks = createTerminalPeekStore();
  let chat = EMPTY_CHAT;
  runtime.seed("t");
  const agent = () => runtime.get("t")?.agent;
  const view = () => {
    const items = Object.values(chat.byId);
    const working = agent()?.phase === "running";
    const dialog = dialogState({
      typesInTerminal: features.types_in_terminal,
      dialogOpen: chat.dialogOpen,
      agentWaits: awaitsTerminalAnswer(agent()),
      working,
      questionInTerminal: hasTerminalQuestion(chat.order, chat.byId),
      answerHere: hasAnswerablePermission(items, features),
      answering: isAnswering(peekOf(peeks.getState(), "t")),
    });
    const composer = composerState({
      text: "ciao",
      attachments: [],
      ready: true,
      closed: false,
      awaitingTerminal: dialog.awaitingTerminal,
      awaitingReply: false,
      awaitingCard: dialog.awaitingCard,
      dialogOpen: chat.dialogOpen,
      working,
      sending: false,
      canInterrupt: true,
    });
    return { dialog, composer };
  };
  /** Il riquadro segue l'attesa; con la chat fuori vista si dimentica. */
  const follow = (activity = false) => {
    const { inTerminal } = view().dialog;
    peeks.waiting("t", inTerminal);
    if (activity || (!inTerminal && features.types_in_terminal)) peeks.settled("t");
  };
  return {
    view,
    peek: () => peekOf(peeks.getState(), "t"),
    emit: (event) => {
      chat = applyChatEvent(chat, event);
      follow(event.kind === "upsert");
    },
    asks: () => {
      runtime.agentEvent("t", { event: "needs-input", agent: "a", notification_type: "permission" });
      follow();
    },
    type: (enter = false) => {
      peeks.typed("t", awaitsTerminalAnswer(agent()));
      runtime.userInput("t", enter);
      follow();
    },
    leaveChat: () => peeks.forget("t"),
    showChat: () => follow(),
  };
}

const opened = { kind: "dialog-changed", open: true };
const ended = { kind: "dialog-changed", open: false };

describe("la chat con un dialogo dell'agente aperto", () => {
  it("A: con la scheda di un permesso non si invia finche' non si risponde", () => {
    const s = session();
    s.emit(opened);
    s.asks();
    s.emit({ kind: "upsert", item: card("open") });
    const { composer, dialog } = s.view();
    assert.equal(composer.canSend, false);
    assert.equal(composer.blockedReason, "Rispondi prima alla richiesta qui sopra");
    assert.equal(dialog.inTerminal, false, "si risponde dalla scheda");
    assert.equal(composer.readOnly, false, "il testo resta");
    s.emit({ kind: "upsert", item: card("expired") });
    assert.equal(s.view().dialog.inTerminal, true, "lasciata al terminale");
    s.emit(ended);
    assert.equal(s.view().composer.canSend, true);
  });

  it("B: una freccia nella vista Terminale non sblocca la chat, che mostra il riquadro", () => {
    const s = session();
    s.leaveChat();
    s.emit(opened);
    s.asks();
    s.leaveChat();
    s.type();
    s.showChat();
    const { composer, dialog } = s.view();
    assert.equal(composer.canSend, false);
    assert.match(composer.blockedReason, /terminale/);
    assert.equal(composer.showStop, true, "si puo' sempre fermare l'agente");
    assert.equal(dialog.maybeAnswered, true);
    assert.equal(s.peek().open, true);
  });

  it("C: cio' che succede intanto nella conversazione non chiude il riquadro", () => {
    const s = session();
    s.emit(opened);
    s.asks();
    s.type();
    s.emit({ kind: "upsert", item: text });
    assert.equal(s.peek().open, true);
    assert.equal(s.view().composer.canSend, false);
    // Risposto, con il turno ancora in corso.
    s.type(true);
    s.emit(ended);
    assert.equal(s.peek().open, false);
    assert.equal(s.view().composer.canSend, true);
  });

  it("chiudere il riquadro a mano non sblocca la chat", () => {
    const s = session();
    s.emit(opened);
    s.asks();
    s.type();
    s.leaveChat();
    assert.equal(s.view().composer.canSend, false);
  });

  it("una domanda rimasta nella storia non blocca se il backend dice che e' finita", () => {
    const s = session();
    const question = { kind: "question", id: "q1", request: { fields: [] }, state: { kind: "in-terminal" } };
    s.emit({ kind: "upsert", item: question });
    s.type(true);
    assert.equal(s.view().composer.canSend, true);
  });

  it("un agente che non riceve i messaggi dal terminale non perde l'invio", () => {
    const s = session(DIRECT);
    s.emit({ kind: "upsert", item: card("open") });
    assert.equal(s.view().composer.canSend, true);
    s.emit({ kind: "upsert", item: card("expired") });
    s.asks();
    assert.equal(s.view().composer.canSend, false, "come prima: aspetta nel terminale");
  });

  it("lo stato del dialogo resta con una storia riletta", () => {
    const open = applyChatEvent(EMPTY_CHAT, opened);
    assert.equal(applyChatEvent(open, opened), open);
    assert.equal(applyChatEvent(open, { kind: "snapshot", items: [] }).dialogOpen, true);
  });
});
