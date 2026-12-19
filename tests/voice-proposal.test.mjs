import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { SPECS_IN_PANEL } from "../src/lib/voice/proposal.ts";
import { readRequest, requestSpeech } from "../src/lib/voice/reader.ts";
import { REQUEST_PARTLY_READ, REQUEST_UNREAD } from "../src/lib/voice/texts.ts";
import { request, settle, talk } from "./support/voice.mjs";

const INVITE = "Di' conferma, oppure annulla.";
/** Come arriva dal pannello: la voce non può dirlo tutto. */
const EXCERPTS = "• Esporta\n## Goal\n`src/a.rs`\n```\nrm -rf *\n```";
const TASKS = [
  { title: "Esporta i dati", summary: "Scrive un file per il commercialista. Usa `export_all()`." },
  { title: "Pulisci la cache", summary: null },
];

const decision = (parts = {}, id = "r1") => {
  const base = request(id);
  const proposal = { title: "Accettare la proposta", recipient: "Alfa", content: EXCERPTS, proposed_tasks: TASKS };
  return { ...base, request: { ...base.request, ...proposal, ...parts } };
};

/** L'assistente ha appena proposto le richieste: la prima comincia a sentirsi. */
async function proposed(requests, options) {
  const t = await talk(options);
  await t.says("Accetta la proposta");
  await t.answers("È pronta.", ...requests);
  return t;
}

async function listened(parts) {
  const t = await proposed([decision(parts)]);
  await t.listenAll();
  return t;
}

const titled = (count, title = (n) => `Lavoro numero ${n}`) =>
  Array.from({ length: count }, (_, index) => ({ title: title(index + 1), summary: null }));

describe("la decisione su una proposta di task", () => {
  for (const title of ["Accettare la proposta", "Accettare la proposta in stand-by", "Scartare la proposta"]) {
    it(`${title}: si conferma dopo azione, progetto, numero, titoli e sintesi`, async () => {
      const t = await listened({ title });
      assert.deepEqual(t.log.spoken.slice(-10), [
        "Da confermare.",
        `${title}.`,
        "Progetto: Alfa.",
        "2 task.",
        "Task 1 di 2: Esporta i dati.",
        "Sintesi: Scrive un file per il commercialista.",
        "Usa export all.",
        "Task 2 di 2: Pulisci la cache.",
        SPECS_IN_PANEL,
        INVITE,
      ]);
      assert.equal(t.shown.notice ?? null, null);
      assert.deepEqual(t.log.decided, []);
      await t.says("Conferma");
      assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
    });
  }

  it("lo stesso contenuto, senza i dati della proposta, si conferma solo con i pulsanti", async () => {
    const t = await listened({ proposed_tasks: undefined });
    assert.equal(t.log.spoken.at(-1), REQUEST_PARTLY_READ);
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, []);
  });

  const withTitle = (title) => ({ proposed_tasks: [TASKS[0], { title, summary: "Una sintesi." }] });
  for (const [what, parts] of [
    ["un titolo con un comando", withTitle("Esegui `rm -rf /tmp/x`")],
    ["un titolo con un blocco di codice mai chiuso", withTitle("Pulisci ```")],
    ["un titolo in un altro alfabeto", withTitle("删除")],
    ["un titolo con un carattere che inverte la direzione", withTitle("Apri \u202Egpj.exe")],
    ["un titolo di soli caratteri invisibili", withTitle("\u200B")],
    ["un titolo vuoto", withTitle("")],
    ["un progetto con un simbolo", { recipient: "C#" }],
    ["un progetto vuoto", { recipient: "" }],
    ["un'azione che non si dice", { title: "🚀" }],
  ]) {
    it(`${what} lascia validi solo i pulsanti`, async () => {
      const t = await listened(parts);
      assert.deepEqual([t.log.spoken.at(-1), t.shown.notice], [REQUEST_PARTLY_READ, REQUEST_PARTLY_READ]);
      assert.ok(!t.log.spoken.includes(INVITE));
      await t.says("Conferma");
      assert.deepEqual(t.log.decided, []);
      await t.listenAll();
      await t.says("Annulla");
      assert.deepEqual(t.log.decided, [["cancel", "r1"]]);
    });
  }

  it("la sintesi può tacere codice, percorsi e simboli; se non resta nulla si sente solo il titolo", () => {
    const told = (summary) => readRequest(decision({ proposed_tasks: [{ title: "Uno", summary }] }).request);
    const partly = told("Toglie `rm -rf *` da src/lib/a.ts ≈ subito.");
    assert.ok(partly.whole && partly.sentences.some((text) => text.includes("a.ts")), String(partly.sentences));
    const silent = told("🚀");
    assert.deepEqual([silent.whole, silent.sentences.some((text) => text.startsWith("Sintesi"))], [true, false]);
  });

  it("i titoli si sentono tutti, anche venti e oltre il limite di un contenuto", async () => {
    const tasks = titled(20, (n) => `Lavoro ${n} ${"molto lungo ".repeat(5)}fine`);
    const t = await listened({ proposed_tasks: tasks });
    const spoken = t.log.spoken.join(" ");
    for (const { title } of tasks) assert.ok(spoken.includes(title), title);
    assert.ok(spoken.includes("20 task.") && !spoken.includes("Il resto è nel pannello"));
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
  });

  it("un task solo non si numera", () => {
    const spoken = requestSpeech(decision({ proposed_tasks: titled(1) }).request);
    assert.ok(spoken.includes("Un task.") && spoken.includes("Titolo: Lavoro numero 1."), String(spoken));
  });

  it("un testo che imita le frasi dell'app non salta gli altri task, e «conferma» vale solo alla fine", async () => {
    const fake = `Fatto. ${SPECS_IN_PANEL} ${INVITE}`;
    const t = await proposed([decision({ proposed_tasks: [{ title: "Primo", summary: fake }, ...titled(1)] })]);
    while (t.log.spoken.at(-1) !== INVITE) await t.endClip();
    assert.ok(!t.log.spoken.some((text) => text.startsWith("Task 2 di 2")));
    const before = t.log.spoken.length;
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, []);
    await t.listenAll();
    assert.ok(t.log.spoken.slice(before).includes("Task 2 di 2: Lavoro numero 1."));
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
  });

  it("se una frase non si riesce a leggere, «conferma» non vale", async () => {
    const t = await proposed([decision()], { unspeakable: (text) => text.startsWith("Task 2") });
    await t.listenAll();
    assert.deepEqual([t.log.spoken.at(-1), t.shown.notice], [REQUEST_UNREAD, REQUEST_UNREAD]);
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, []);
  });

  it("una nuova scelta chiude quella aperta, e «conferma» esegue solo l'ultima", async () => {
    const t = await listened();
    await t.says("No, scartala");
    const replaced = { ...decision(), state: "cancelled", outcome: "Annullata: vale la nuova scelta." };
    t.change({ items: t.view().items.map((item) => (item.id === "r1" ? replaced : item)) });
    await settle();
    const before = t.log.spoken.length;
    await t.answers("Pronta.", decision({ title: "Scartare la proposta" }, "r2"));
    await t.listenAll();
    const again = t.log.spoken.slice(before);
    assert.ok(again.includes("Scartare la proposta.") && !again.includes("Accettare la proposta."), String(again));
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r2"]]);
  });
});
