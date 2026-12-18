import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { EMPTY_CHAT, applyChatEvent } from "../src/lib/chatState.ts";
import {
  canAnswerPermission,
  diffLineKind,
  diffStats,
  diffsStats,
  hasAnswerablePermission,
  permissionLabel,
  permissionStateLabel,
  todoStatusLabel,
  toolStatusLabel,
  turnOutcomeLabel,
  usageLabel,
} from "../src/lib/chatFormat.ts";

const user = (id, text = "ciao") => ({ kind: "user", id, text, origin: "chat", truncated: false });
const assistant = (id, text = "", streaming = true) => ({ kind: "assistant", id, text, streaming, truncated: false });
const reasoning = (id, text = "") => ({ kind: "reasoning", id, text, streaming: true, truncated: false });
const permission = (state = { kind: "open" }) => ({
  kind: "permission",
  id: "p1",
  tool: "Bash",
  summary: "ls",
  resources: [],
  options: ["once", "reject"],
  state,
});

const snapshot = (...items) => ({ kind: "snapshot", items });
const start = (...items) => applyChatEvent(EMPTY_CHAT, snapshot(...items));

describe("chatState: eventi", () => {
  it("snapshot sostituisce tutto e conserva lo stato di chiusura", () => {
    const s = start(user("a"), user("b"));
    assert.deepEqual(s.order, ["a", "b"]);
    const closed = applyChatEvent(s, { kind: "closed", reason: "fine" });
    const next = applyChatEvent(closed, snapshot(user("c")));
    assert.deepEqual(next.order, ["c"]);
    assert.equal(next.byId.a, undefined);
    assert.equal(next.closed, true);
    assert.equal(next.closedReason, "fine");
  });

  it("snapshot con id ripetuto: ultima voce, posizione della prima", () => {
    const s = start(user("a", "uno"), user("b"), user("a", "due"));
    assert.deepEqual(s.order, ["a", "b"]);
    assert.equal(s.byId.a.text, "due");
  });

  it("upsert accoda una voce nuova", () => {
    const s = applyChatEvent(start(user("a")), { kind: "upsert", item: user("b") });
    assert.deepEqual(s.order, ["a", "b"]);
  });

  it("upsert sostituisce sul posto e solo la voce toccata cambia identita'", () => {
    const s = start(user("a"), user("b"), user("c"));
    const updated = user("b", "nuovo");
    const next = applyChatEvent(s, { kind: "upsert", item: updated });
    assert.deepEqual(next.order, ["a", "b", "c"]);
    assert.equal(next.order, s.order);
    assert.equal(next.byId.b, updated);
    assert.equal(next.byId.a, s.byId.a);
    assert.equal(next.byId.c, s.byId.c);
    assert.notEqual(next, s);
  });

  it("append-text accoda al testo di assistente e ragionamento", () => {
    const s = start(assistant("a", "Ci"), reasoning("r", "pen"), user("u"));
    const one = applyChatEvent(s, { kind: "append-text", id: "a", delta: "ao" });
    assert.equal(one.byId.a.text, "Ciao");
    assert.equal(one.byId.r, s.byId.r);
    assert.equal(one.byId.u, s.byId.u);
    assert.equal(one.order, s.order);
    const two = applyChatEvent(one, { kind: "append-text", id: "r", delta: "so" });
    assert.equal(two.byId.r.text, "penso");
    assert.equal(two.byId.a, one.byId.a);
  });

  it("append-text ignorato: id sconosciuto, altro tipo di voce, delta vuoto", () => {
    const s = start(assistant("a", "x"), user("u"));
    assert.equal(applyChatEvent(s, { kind: "append-text", id: "zzz", delta: "y" }), s);
    assert.equal(applyChatEvent(s, { kind: "append-text", id: "u", delta: "y" }), s);
    assert.equal(applyChatEvent(s, { kind: "append-text", id: "a", delta: "" }), s);
    assert.equal(applyChatEvent(s, { kind: "append-text", id: "toString", delta: "y" }), s);
  });

  it("remove toglie la voce; id sconosciuto = stesso stato", () => {
    const s = start(user("a"), user("b"));
    const next = applyChatEvent(s, { kind: "remove", id: "a" });
    assert.deepEqual(next.order, ["b"]);
    assert.equal(next.byId.a, undefined);
    assert.equal(next.byId.b, s.byId.b);
    assert.equal(applyChatEvent(s, { kind: "remove", id: "zzz" }), s);
  });

  it("closed segna la chiusura con il motivo; ripetuto uguale = stesso stato", () => {
    const s = start(user("a"));
    const closed = applyChatEvent(s, { kind: "closed", reason: null });
    assert.equal(closed.closed, true);
    assert.equal(closed.closedReason, null);
    assert.equal(closed.byId, s.byId);
    assert.equal(applyChatEvent(closed, { kind: "closed", reason: null }), closed);
    assert.equal(applyChatEvent(closed, { kind: "closed", reason: "x" }).closedReason, "x");
  });

  it("non muta lo stato precedente", () => {
    const s = start(assistant("a", "x"));
    const before = JSON.stringify(s);
    applyChatEvent(s, { kind: "append-text", id: "a", delta: "y" });
    applyChatEvent(s, { kind: "remove", id: "a" });
    assert.equal(JSON.stringify(s), before);
  });
});

describe("chatFormat: diff", () => {
  it("diffLineKind classifica le righe di un diff unificato", () => {
    assert.equal(diffLineKind("+++ b/a.ts"), "meta");
    assert.equal(diffLineKind("--- a/a.ts"), "meta");
    assert.equal(diffLineKind("diff --git a/a b/a"), "meta");
    assert.equal(diffLineKind("index 1..2 100644"), "meta");
    assert.equal(diffLineKind("@@ -1,2 +1,3 @@"), "hunk");
    assert.equal(diffLineKind("+nuova"), "add");
    assert.equal(diffLineKind("-vecchia"), "del");
    assert.equal(diffLineKind(" contesto"), "ctx");
    assert.equal(diffLineKind(""), "ctx");
  });

  it("diffStats conta aggiunte e rimozioni senza le intestazioni", () => {
    const patch = ["--- a/a", "+++ b/a", "@@ -1 +1,2 @@", "-x", "+y", "+z", " c"].join("\n");
    assert.deepEqual(diffStats(patch), { added: 2, removed: 1 });
    assert.deepEqual(diffStats(""), { added: 0, removed: 0 });
  });

  it("diffsStats somma i file; senza diff e' null", () => {
    assert.equal(diffsStats([]), null);
    assert.deepEqual(diffsStats([{ patch: "+a\n+b" }, { patch: "-c" }]), { added: 2, removed: 1 });
  });
});

describe("chatFormat: permessi e testi", () => {
  it("permissionLabel", () => {
    assert.equal(permissionLabel("once"), "Consenti");
    assert.equal(permissionLabel("always"), "Consenti sempre");
    assert.equal(permissionLabel("reject"), "Nega");
  });

  it("permissionStateLabel: aperto = null", () => {
    assert.equal(permissionStateLabel({ kind: "open" }), null);
    assert.equal(permissionStateLabel({ kind: "expired" }), "Non più in attesa");
    assert.equal(permissionStateLabel({ kind: "in-terminal" }), "Da rispondere nel terminale");
    assert.equal(permissionStateLabel({ kind: "answered", decision: "once" }), "Consentito");
    assert.equal(permissionStateLabel({ kind: "answered", decision: "always" }), "Consentito sempre");
    assert.equal(permissionStateLabel({ kind: "answered", decision: "reject" }), "Negato");
  });

  it("canAnswerPermission: serve permesso aperto e feature attiva", () => {
    const yes = { permission_reply: true, question_reply: true, interrupt: false };
    const no = { permission_reply: false, question_reply: false, interrupt: true };
    assert.equal(canAnswerPermission(permission(), yes), true);
    assert.equal(canAnswerPermission(permission(), no), false);
    assert.equal(canAnswerPermission(permission(), null), false);
    assert.equal(canAnswerPermission(permission({ kind: "expired" }), yes), false);
    assert.equal(canAnswerPermission(permission({ kind: "answered", decision: "once" }), yes), false);
    assert.equal(canAnswerPermission(user("u"), yes), false);
  });

  it("hasAnswerablePermission: almeno una card aperta a cui rispondere dalla chat", () => {
    const yes = { permission_reply: true, question_reply: true, interrupt: false };
    const no = { permission_reply: false, question_reply: false, interrupt: true };
    const released = permission({ kind: "in-terminal" });
    assert.equal(hasAnswerablePermission([user("u"), released, permission()], yes), true);
    assert.equal(hasAnswerablePermission([user("u"), released, permission()], no), false);
    assert.equal(hasAnswerablePermission([user("u"), released], yes), false);
    assert.equal(hasAnswerablePermission([], yes), false);
  });

  it("etichette di stato", () => {
    assert.equal(toolStatusLabel("running"), "In corso");
    assert.equal(toolStatusLabel("error"), "Errore");
    assert.equal(todoStatusLabel("in-progress"), "In corso");
    assert.equal(todoStatusLabel("done"), "Fatto");
    assert.equal(turnOutcomeLabel("interrupted"), "Turno interrotto");
    assert.equal(usageLabel({ input_tokens: 1200, output_tokens: 950 }), "1,2k in · 950 out");
  });
});
