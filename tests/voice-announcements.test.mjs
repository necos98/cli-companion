import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { waitingProposals } from "../src/lib/voice/announcements.ts";
import { IDLE_MAX_MS, RELEASE_TAIL_MS, ROOM_TAIL_MS } from "../src/lib/voice/conversation.ts";
import { NOTHING_TO_CONFIRM, REQUEST_UNREAD } from "../src/lib/voice/texts.ts";
import { STARTED_AT, announcement, proposal, request, settle, talk } from "./support/voice.mjs";

const INVITE = "Di' conferma, oppure annulla.";
const DECIDED = "La proposta è già stata decisa.";

/** Quante volte si è cominciato a leggere la proposta `id`. */
const readings = (t, id) => t.log.spoken.filter((text) => text === `Titolo: Lavoro ${id}.`).length;

/** La proposta `p1` è arrivata e si è sentita fino in fondo. */
async function heard(options) {
  const t = await talk(options);
  await t.pending(proposal("p1"));
  await t.listenAll();
  return t;
}

describe("una proposta arrivata durante la conversazione", () => {
  it("si annuncia da sola con progetto e riepilogo, e «conferma» la accetta", async () => {
    const t = await heard();
    assert.deepEqual(t.log.spoken.slice(0, 6), [
      "Da confermare.",
      "Accettare la proposta.",
      "Progetto: Alfa.",
      "Un task.",
      "Titolo: Lavoro p1.",
      "Sintesi: Una sintesi.",
    ]);
    assert.equal(t.log.spoken.at(-1), INVITE);
    assert.deepEqual(t.log.decided, []);
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r-p1"]]);
    assert.deepEqual([t.log.asked, t.log.interrupts], [[], 0], "non passa dal modello");
  });

  it("«annulla» chiude solo la richiesta: la proposta resta, e non si annuncia più", async () => {
    const t = await heard();
    await t.says("Annulla");
    assert.deepEqual(t.log.decided, [["cancel", "r-p1"]]);
    await t.listenAll();
    await t.pending(proposal("p1"));
    assert.deepEqual([t.log.announced, readings(t, "p1")], [["p1"], 1]);
  });

  it("aspetta che l'utente abbia finito di parlare", async () => {
    const t = await talk();
    t.hear({ kind: "heard" });
    t.hear({ kind: "speaking" });
    await t.pending(proposal("p1"));
    t.hear({ kind: "closed", silence_ms: 700 });
    await settle();
    assert.deepEqual([t.shown.phase, t.log.announced], ["transcribing", []]);
    t.hear({ kind: "text", text: "" });
    await settle();
    assert.deepEqual(t.log.announced, ["p1"]);
  });

  it("aspetta la fine della risposta, anche di quella che si sta leggendo", async () => {
    const t = await talk();
    await t.says("Come va?");
    await t.pending(proposal("p1"));
    assert.deepEqual([t.shown.phase, t.log.announced], ["thinking", []]);
    await t.answers("Bene. Tutto fermo.");
    assert.deepEqual([t.shown.phase, t.log.announced], ["speaking", []]);
    await t.endClip();
    assert.deepEqual(t.log.announced, []);
    await t.listenAll();
    assert.deepEqual([t.log.announced, readings(t, "p1")], [["p1"], 1]);
  });

  it("aspetta che un'altra richiesta sia decisa", async () => {
    const t = await talk();
    await t.says("Scrivi ad Alfa");
    await t.answers("È pronta.", request());
    await t.pending(proposal("p1"));
    await t.listenAll();
    assert.deepEqual(t.log.announced, []);
    await t.says("Conferma");
    await t.listenAll();
    assert.deepEqual([t.log.decided, t.log.announced], [[["confirm", "r1"]], ["p1"]]);
  });

  it("aspetta la fine di una correzione", async () => {
    const t = await talk();
    await t.says("Apri panca china");
    t.conversation.correct();
    t.change({ phase: "idle" });
    await t.pending(proposal("p1"));
    assert.deepEqual([t.shown.phase, t.log.announced], ["correcting", []]);
    t.conversation.corrected();
    await settle();
    assert.deepEqual(t.log.announced, ["p1"]);
  });

  it("aspetta che la conversazione sia pronta", async () => {
    const t = await talk({ ready: false });
    await t.pending(proposal("p1"));
    assert.deepEqual([t.shown.phase, t.log.announced], ["starting", []]);
  });

  it("due insieme si annunciano una dopo l'altra, in ordine di arrivo e una volta sola", async () => {
    const t = await talk();
    const both = [proposal("p2", STARTED_AT + 20), proposal("p1", STARTED_AT + 10)];
    await t.pending(...both);
    await t.listenAll();
    assert.deepEqual(t.log.announced, ["p1"], "la seconda richiesta non si apre prima del suo turno");
    await t.says("Conferma");
    await t.listenAll();
    await t.says("Annulla");
    await t.listenAll();
    await t.pending(...both);
    assert.deepEqual(t.log.announced, ["p1", "p2"]);
    assert.deepEqual([readings(t, "p1"), readings(t, "p2")], [1, 1]);
    assert.deepEqual(t.log.decided, [
      ["confirm", "r-p1"],
      ["cancel", "r-p2"],
    ]);
  });

  it("se arriva mentre se ne apre un'altra non si aprono insieme", async () => {
    let opened;
    const t = await talk({ onAnnounce: (p, open) => new Promise((resolve) => (opened = () => resolve(open(p)))) });
    await t.pending(proposal("p1"));
    await t.pending(proposal("p1"), proposal("p2"));
    assert.deepEqual(t.log.announced, ["p1"]);
    opened();
    await settle();
    await t.listenAll();
    assert.deepEqual([t.log.announced, readings(t, "p1")], [["p1"], 1]);
  });

  it("se l'utente comincia a parlare mentre si apre, si legge dopo la risposta", async () => {
    let opened;
    const t = await talk({ onAnnounce: (p, open) => new Promise((resolve) => (opened = () => resolve(open(p)))) });
    await t.pending(proposal("p1"));
    t.hear({ kind: "heard" });
    opened();
    await settle();
    assert.equal(readings(t, "p1"), 0);
    t.hear({ kind: "closed", silence_ms: 700 });
    t.hear({ kind: "text", text: "Come va?" });
    await settle();
    await t.answers("Bene.");
    await t.listenAll();
    assert.equal(readings(t, "p1"), 1);
  });
});

describe("dopo l'annuncio", () => {
  it("se l'utente parla d'altro non si rilegge da sola; «conferma» la fa rileggere prima di valere", async () => {
    const t = await heard();
    await t.says("Come va la coda?");
    await t.answers("Bene.");
    await t.listenAll();
    await t.time.advance(IDLE_MAX_MS / 2);
    assert.equal(readings(t, "p1"), 1);
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, []);
    await t.listenAll();
    assert.equal(readings(t, "p1"), 2);
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r-p1"]]);
  });

  it("interrotta a metà con una frase, con il pulsante o con una correzione, non ricomincia", async () => {
    const stops = {
      frase: async (t) => {
        await t.says("Come va la coda?");
        await t.answers("Bene.");
      },
      pulsante: (t) => t.conversation.interrupt(),
      correzione: (t) => {
        t.conversation.correct();
        t.conversation.corrected();
      },
    };
    for (const [what, stop] of Object.entries(stops)) {
      const t = await talk();
      await t.pending(proposal("p1"));
      while (readings(t, "p1") === 0) await t.endClip();
      await stop(t);
      await t.listenAll();
      assert.deepEqual([readings(t, "p1"), t.shown.phase], [1, "listening"], what);
      await t.says("Conferma");
      assert.deepEqual(t.log.decided, [], what);
      await t.listenAll();
      assert.equal(readings(t, "p1"), 2, what);
    }
  });

  it("«conferma» detta sopra la voce la fa rileggere", async () => {
    const t = await talk();
    await t.pending(proposal("p1"));
    while (readings(t, "p1") === 0) await t.endClip();
    await t.says("Conferma");
    await t.listenAll();
    assert.deepEqual([t.log.decided, readings(t, "p1")], [[], 2]);
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r-p1"]]);
  });

  it("una richiesta chiesta dall'utente si legge e si decide anche con l'annuncio ancora aperto", async () => {
    const t = await heard();
    await t.says("Scrivi ad Alfa di eseguire i test");
    await t.answers("È pronta.", request());
    await t.listenAll();
    assert.ok(t.log.spoken.includes("Contenuto: Esegui i test."), String(t.log.spoken));
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
    await t.listenAll();
    assert.equal(readings(t, "p1"), 1);
  });

  it("«conferma» vale per l'annuncio appena sentito, anche se intanto si è aperta un'altra richiesta", async () => {
    const t = await heard();
    // Chiesta con la tastiera.
    t.change({ items: [...t.view().items, request()] });
    await settle();
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r-p1"]]);
  });

  it("«conferma» seguita subito da un'altra frase non la fa rileggere", async () => {
    const t = await heard();
    await t.says("Come va la coda?");
    await t.answers("Bene.");
    await t.listenAll();
    for (const kind of ["heard", "closed", "heard"]) t.hear({ kind, silence_ms: 700 });
    t.hear({ kind: "text", text: "Conferma" });
    t.hear({ kind: "closed", silence_ms: 700 });
    t.hear({ kind: "text", text: "Anzi, apri Alfa" });
    await settle();
    await t.answers("Aperta.");
    await t.listenAll();
    assert.deepEqual([t.log.decided, readings(t, "p1")], [[], 1]);
  });

  it("una richiesta chiesta dall'utente si rilegge da sola, come prima", async () => {
    const t = await heard();
    await t.says("Scrivi ad Alfa di eseguire i test");
    await t.answers("È pronta.", request());
    await t.listenAll();
    await t.says("Aspetta");
    const before = t.log.spoken.length;
    await t.answers("Va bene.");
    await t.listenAll();
    const again = t.log.spoken.slice(before);
    assert.ok(again.includes("Contenuto: Esegui i test.") && !again.includes("Titolo: Lavoro p1."), String(again));
  });

  for (const [said, title] of [
    ["Scartala", "Scartare la proposta"],
    ["Mettila in stand-by", "Accettare la proposta in stand-by"],
  ]) {
    it(`«${said}» prende il suo posto, e «conferma» esegue l'ultima scelta`, async () => {
      const t = await heard();
      await t.says(said);
      await t.closes("r-p1", "cancelled", "Annullata: vale la nuova scelta.");
      const asked = { ...announcement("p1"), id: "r2", announced: false };
      const before = t.log.spoken.length;
      await t.answers("Pronta.", { ...asked, request: { ...asked.request, title } });
      await t.listenAll();
      const again = t.log.spoken.slice(before);
      assert.ok(again.includes(`${title}.`) && !again.includes("Accettare la proposta."), String(again));
      await t.says("Conferma");
      assert.deepEqual(t.log.decided, [["confirm", "r2"]]);
    });
  }

  it("decisa altrove durante la lettura: la voce smette e «conferma» non esegue nulla", async () => {
    const t = await talk();
    await t.pending(proposal("p1"));
    await t.endClip();
    await t.pending();
    await t.closes("r-p1", "outdated", DECIDED);
    await t.listenAll();
    assert.deepEqual([readings(t, "p1"), t.log.spoken.at(-1)], [0, DECIDED]);
    await t.says("Conferma");
    assert.deepEqual([t.log.decided, t.log.spoken.at(-1)], [[], NOTHING_TO_CONFIRM]);
  });

  it("decisa altrove dopo la lettura: «conferma» non esegue nulla, e tocca alla prossima", async () => {
    const t = await heard();
    await t.pending(proposal("p2"));
    await t.closes("r-p1", "outdated", DECIDED);
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, []);
    await t.listenAll();
    assert.deepEqual([t.log.announced, readings(t, "p2")], [["p1", "p2"], 1]);
  });

  it("se la voce non riesce a leggerla, «conferma» non vale e non si riprova da soli", async () => {
    const t = await heard({ unspeakable: (text) => text.startsWith("Titolo") });
    assert.deepEqual([t.log.spoken.at(-1), t.shown.notice], [REQUEST_UNREAD, REQUEST_UNREAD]);
    const spoken = t.log.spoken.length;
    await t.time.advance(IDLE_MAX_MS / 2);
    assert.equal(t.log.spoken.length, spoken);
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, []);
  });

  it("leggerla conta come attività, poi due minuti di silenzio spengono il microfono", async () => {
    const t = await talk();
    await t.time.advance(IDLE_MAX_MS - 1);
    await t.pending(proposal("p1"), proposal("p2"));
    await t.time.advance(IDLE_MAX_MS);
    assert.equal(t.shown.phase, "speaking");
    await t.listenAll();
    await t.time.advance(IDLE_MAX_MS - ROOM_TAIL_MS - 1);
    assert.equal(t.shown.phase, "listening");
    await t.time.advance(1);
    assert.deepEqual([t.shown.phase, t.log.micOpen, t.log.announced], ["off", false, ["p1"]]);
  });
});

describe("cosa non si annuncia", () => {
  it("le proposte di prima dell'avvio, anche se la loro coda arriva tardi", async () => {
    const before = proposal("p0", STARTED_AT - 1);
    // Già in attesa, con un orologio che nel frattempo è tornato indietro.
    const waiting = proposal("p1");
    const t = await talk({ proposals: [waiting] });
    await t.pending(waiting, before);
    assert.deepEqual([t.log.announced, t.log.spoken], [[], []]);
  });

  it("quelle decise prima del momento libero", async () => {
    const t = await talk();
    await t.says("Come va?");
    await t.pending(proposal("p1"));
    await t.pending();
    await t.answers("Bene.");
    await t.listenAll();
    assert.deepEqual([t.log.announced, t.log.spoken], [[], ["Bene."]]);
  });

  it("quelle che il backend trova già decise: si passa alla prossima", async () => {
    const t = await talk({ onAnnounce: (p, open) => p.id !== "p1" && open(p) });
    await t.pending(proposal("p1"), proposal("p2"));
    await t.listenAll();
    assert.deepEqual([t.log.announced, readings(t, "p1"), readings(t, "p2")], [["p1", "p2"], 0, 1]);
  });

  it("una richiesta chiusa prima di leggerla: non se ne dice nemmeno l'esito", async () => {
    let opened;
    const t = await talk({ onAnnounce: (p, open) => new Promise((resolve) => (opened = () => resolve(open(p)))) });
    await t.pending(proposal("p1"));
    t.hear({ kind: "heard" });
    opened();
    await settle();
    await t.closes("r-p1", "outdated", DECIDED);
    t.hear({ kind: "dropped" });
    await settle();
    assert.deepEqual(t.log.spoken, []);
  });

  it("un annuncio rimasto da un'altra conversazione: si rilegge solo se l'utente vuole deciderlo", async () => {
    const t = await talk({ items: [announcement("p1")], proposals: [proposal("p1")] });
    assert.deepEqual([t.shown.phase, t.log.spoken], ["listening", []]);
    await t.says("Conferma");
    await t.listenAll();
    assert.deepEqual([t.log.decided, readings(t, "p1")], [[], 1]);
  });

  it("un errore si registra, non si riprova e non ferma la conversazione", async () => {
    const onAnnounce = (p, open) => {
      if (p.id === "p1") throw new Error("assistente spento");
      open(p);
    };
    const t = await talk({ onAnnounce });
    await t.pending(proposal("p1"));
    await t.pending(proposal("p1"));
    assert.deepEqual([t.log.announced, t.log.errors], [["p1"], ["annuncio di una proposta"]]);
    await t.says("Come va?");
    await t.answers("Bene.");
    await t.pending(proposal("p1"), proposal("p2"));
    await t.listenAll();
    assert.deepEqual([t.log.asked, t.log.announced], [["Come va?"], ["p1", "p2"]]);
  });

  it("a conversazione chiusa, nulla", async () => {
    const t = await talk();
    t.conversation.close(null);
    await t.pending(proposal("p1"));
    assert.deepEqual([t.log.announced, t.shown.phase], [[], "off"]);
  });

  it("le code dei workspace non visibili e le proposte che non sono di task", () => {
    const board = (...ids) => ({
      proposals: ids.map((id) => ({ id, source_tab: "t", created_at: 5, tasks: [] })),
      settings_proposals: [{ id: "impostazioni" }],
    });
    const boards = { visibile: board("p1", "p2"), archiviato: board("p3") };
    assert.deepEqual(waitingProposals(boards, [{ id: "visibile" }, { id: "non ancora caricato" }]), [
      { workspaceId: "visibile", id: "p1", createdAt: 5 },
      { workspaceId: "visibile", id: "p2", createdAt: 5 },
    ]);
  });
});

describe("tenendo premuto per parlare", () => {
  const hold = { settings: { mode: "hold" } };

  async function saysHolding(t, text) {
    t.conversation.press();
    await t.says(text);
    t.conversation.release();
    await t.time.advance(RELEASE_TAIL_MS + ROOM_TAIL_MS);
    t.hear({ kind: "dropped" });
    await settle();
  }

  it("si annuncia senza che l'utente prema, e il microfono resta chiuso", async () => {
    const t = await heard(hold);
    assert.deepEqual([readings(t, "p1"), t.shown.phase], [1, "ready"]);
    assert.equal(await t.sends(), false);
    await saysHolding(t, "Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r-p1"]]);
  });

  it("mentre si preme aspetta; se si preme durante la lettura non ricomincia da sola", async () => {
    const t = await talk(hold);
    t.conversation.press();
    await t.pending(proposal("p1"));
    assert.deepEqual(t.log.announced, []);
    t.conversation.release();
    await t.time.advance(RELEASE_TAIL_MS);
    t.hear({ kind: "dropped" });
    await settle();
    assert.deepEqual(t.log.announced, ["p1"]);
    while (readings(t, "p1") === 0) await t.endClip();
    t.conversation.press();
    t.conversation.release();
    await t.time.advance(RELEASE_TAIL_MS + ROOM_TAIL_MS);
    t.hear({ kind: "dropped" });
    await settle();
    assert.deepEqual([readings(t, "p1"), t.shown.phase], [1, "ready"]);
  });
});
