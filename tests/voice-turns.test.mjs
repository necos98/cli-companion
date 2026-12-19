import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { IDLE_MAX_MS, RELEASE_TAIL_MS, ROOM_TAIL_MS } from "../src/lib/voice/conversation.ts";
import { request, settle, talk } from "./support/voice.mjs";

const HEARD = { kind: "heard" };
const SPEAKING = { kind: "speaking" };
const CLOSED = { kind: "closed", silence_ms: 700 };
const RESET = { kind: "reset" };
const said = (text) => ({ kind: "text", text });
const LAST_SENTENCE = "Di' conferma, oppure annulla.";

/** Il motore manda questi eventi, uno dopo l'altro. */
async function hears(t, ...events) {
  for (const event of events) t.hear(event);
  await settle();
}

/** In silenzio la conversazione si spegne entro il limite e rilascia il microfono. */
async function endsInSilence(t, message) {
  await t.time.advance(IDLE_MAX_MS + ROOM_TAIL_MS);
  assert.deepEqual([t.shown.phase, t.log.micOpen, t.time.pending()], ["off", false, 0], message);
}

describe("un turno comincia prima che arrivi il testo di quello precedente", () => {
  /** La richiesta è in lettura, all'ultima frase. */
  const readingTheLastSentence = async () => {
    const t = await talk();
    await t.says("Scrivi ad Alfa");
    await t.answers("È pronta.", request());
    while (t.log.spoken.at(-1) !== LAST_SENTENCE) await t.endClip();
    return t;
  };

  it("una conferma cominciata sopra la voce non vale, anche se prima c'era un rumore", async () => {
    const t = await readingTheLastSentence();
    await hears(t, HEARD, CLOSED, HEARD, said(""));
    await t.endClip();
    await t.time.advance(ROOM_TAIL_MS);
    await hears(t, CLOSED, said("Conferma"));
    assert.deepEqual(t.log.decided, []);
    // Riletta tutta, la parola vale.
    await t.listenAll();
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
  });

  it("la voce dell'assistente resta riconosciuta come eco", async () => {
    const t = await talk();
    await t.says("Come va?");
    await t.answers("Ci sono due task in attesa. Il primo è di Alfa.");
    await hears(t, HEARD, CLOSED, HEARD, said(""), CLOSED, said("ci sono due task in attesa"));
    assert.deepEqual([t.log.asked, t.shown.interruptible], [["Come va?"], false]);
  });

  it("finché un turno è aperto la voce resta in pausa", async () => {
    const t = await talk();
    await t.says("Come va?");
    await t.answers("Prima. Seconda.");
    await hears(t, HEARD, CLOSED, HEARD, said(""));
    assert.deepEqual([t.log.spoken.at(-1), t.shown.phase], ["[pausa]", "listening"]);
    await hears(t, { kind: "dropped" });
    assert.deepEqual([t.log.spoken.at(-1), t.shown.phase], ["[riprende]", "speaking"]);
  });

  it("la risposta alla prima frase aspetta che l'utente finisca la seconda", async () => {
    const t = await talk();
    await hears(t, HEARD, CLOSED, HEARD, said("Come va?"));
    await t.answers("Bene.");
    assert.deepEqual(t.log.spoken, []);
    await hears(t, { kind: "dropped" });
    assert.deepEqual(t.log.spoken, ["Bene."]);
  });

  it("scoperta l'eco, la frase che l'utente sta già dicendo non si perde", async () => {
    const t = await talk();
    await t.says("Come va?");
    await t.answers("Ci sono due task in attesa. Il primo è di Alfa.");
    await hears(t, HEARD, CLOSED, HEARD, said("ci sono due task in attesa"));
    assert.equal(await t.sends(), true);
    await hears(t, CLOSED, said("Apri Alfa"));
    assert.equal(t.log.asked.at(-1), "Apri Alfa");
  });
});

describe("l'ascolto si chiude con un turno aperto", () => {
  it("«Correggi» mentre si sente una voce: tornando ad ascoltare il silenzio chiude la conversazione", async () => {
    const t = await talk();
    await t.says("Come va?");
    await t.answers("Bene.");
    await t.listenAll();
    await hears(t, HEARD);
    t.conversation.correct();
    await settle();
    t.conversation.corrected();
    await settle();
    assert.equal(t.shown.phase, "listening");
    await endsInSilence(t);
  });

  it("una richiesta aperta si legge, anche se prima si era sentita una voce", async () => {
    const t = await talk();
    await hears(t, HEARD);
    t.conversation.correct();
    await settle();
    t.conversation.corrected();
    await t.answers("È pronta.", request());
    await t.listenAll();
    assert.equal(t.log.spoken.at(-1), LAST_SENTENCE);
  });

  it("una voce sentita un attimo prima che l'app parli non blocca la conversazione", async () => {
    const t = await talk({ settings: { interrupt: false } });
    await t.says("Come va?");
    await t.answers("Bene. Tutto fermo.");
    assert.equal(await t.sends(), false);
    // Era già in viaggio quando l'ascolto si è chiuso: il motore risponde dopo.
    await hears(t, HEARD, RESET);
    await t.listenAll();
    assert.equal(t.log.spoken.at(-1), "Tutto fermo.");
    await endsInSilence(t);
  });
});

describe("ciò che si è detto prima di «Correggi»", () => {
  const correctingWhileTranscribing = async (options) => {
    const t = await talk(options);
    await hears(t, HEARD, SPEAKING, CLOSED);
    t.conversation.correct();
    await settle();
    return t;
  };

  it("non si invia mentre si corregge", async () => {
    const t = await correctingWhileTranscribing();
    await hears(t, said("Scrivi a Beta di fermarsi"));
    assert.deepEqual([t.log.asked, t.shown.phase, t.shown.heard], [[], "correcting", null]);
    t.conversation.corrected();
    assert.equal(t.shown.phase, "listening");
    await endsInSilence(t);
  });

  it("non si invia nemmeno se arriva dopo, e non chiude il turno nuovo", async () => {
    const t = await correctingWhileTranscribing();
    t.conversation.corrected();
    assert.equal(t.shown.phase, "listening");
    await hears(t, HEARD, said("Scrivi a Beta di fermarsi"));
    assert.deepEqual(t.log.asked, []);
    await hears(t, CLOSED);
    assert.equal(t.shown.phase, "transcribing");
    await hears(t, said("Apri Alfa"));
    assert.deepEqual(t.log.asked, ["Apri Alfa"]);
  });

  it("se il suo testo tarda, in silenzio la conversazione si spegne lo stesso", async () => {
    const t = await correctingWhileTranscribing();
    t.conversation.corrected();
    await endsInSilence(t);
  });

  it("non si invia anche se il motore lo sente in ritardo, e non ferma la risposta alla correzione", async () => {
    let restarted = null;
    const t = await talk({ onSignal: (_, event) => (restarted = () => event(RESET)) });
    await t.says("Apri panca china");
    t.conversation.correct();
    await settle();
    t.change({ phase: "thinking" });
    const interrupts = t.log.interrupts;
    t.conversation.corrected();
    await hears(t, HEARD, SPEAKING, CLOSED, said("Anzi no"));
    assert.deepEqual([t.log.asked, t.log.interrupts], [["Apri panca china"], interrupts]);
    restarted();
    await t.answers("Aperta.");
    await t.listenAll();
    await t.says("Grazie");
    assert.equal(t.log.asked.at(-1), "Grazie");
  });

  it("tenendo premuto: correggere mentre si preme o si trascrive non lascia turni aperti", async () => {
    const t = await talk({ settings: { mode: "hold" } });
    t.conversation.press();
    await hears(t, HEARD);
    t.conversation.correct();
    await settle();
    assert.equal(await t.sends(), false);
    t.conversation.release();
    t.conversation.corrected();
    assert.equal(t.shown.phase, "ready");
    t.conversation.press();
    await hears(t, HEARD);
    t.conversation.release();
    await t.time.advance(RELEASE_TAIL_MS);
    t.conversation.correct();
    await hears(t, CLOSED, said("Vecchia"));
    t.conversation.corrected();
    assert.deepEqual([t.log.asked, t.shown.phase], [[], "ready"]);
    await endsInSilence(t);
  });
});

/** Numeri ripetibili (LCG): `next(n)` è fra 0 e n - 1. */
function numbers(seed) {
  let state = seed;
  return (n) => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    return Math.floor((state / 2 ** 32) * n);
  };
}

/**
 * Un motore che segue le regole di `worker.rs`: senza audio non dice nulla, dopo `closed` arriva sempre `text`, e un
 * segnale `reset` butta il turno aperto e lo dice. Gli eventi restano in viaggio finché il test non li consegna.
 */
async function engineTalk(settings) {
  const wire = [];
  let open = false;
  let untold = 0;
  const t = await talk({
    settings,
    onSignal: () => {
      open = false;
      wire.push(RESET);
    },
  });
  const engine = {
    async voice() {
      if (open || !(await t.sends())) return;
      open = true;
      wire.push(HEARD);
    },
    async silence() {
      if (!open || !(await t.sends())) return;
      open = false;
      untold += 1;
      wire.push(SPEAKING, CLOSED);
    },
    async noise() {
      if (!open || !(await t.sends())) return;
      open = false;
      wire.push({ kind: "dropped" });
    },
    transcribes(text) {
      if (untold === 0) return;
      untold -= 1;
      wire.push(said(text));
    },
    async delivers() {
      const event = wire.shift();
      if (event) await hears(t, event);
    },
    /** Nessuno parla più: il motore chiude ciò che sente e dice tutto ciò che sa. */
    async settles() {
      while (wire.length > 0 || untold > 0) {
        engine.transcribes("");
        await engine.delivers();
      }
      await engine.silence();
    },
    idle: () => !open && untold === 0 && wire.length === 0,
  };
  return { t, engine };
}

describe("qualunque intreccio di turni, «Correggi», pausa e ripresa", () => {
  const SEEDS = 150;
  const STEPS = 40;
  const TEXTS = ["", "Come va?", "Conferma", "Annulla", "Bene così"];

  async function play(seed, settings) {
    const next = numbers(seed);
    const { t, engine } = await engineTalk(settings);
    const steps = [
      () => engine.voice(),
      () => engine.silence(),
      () => engine.noise(),
      () => engine.transcribes(TEXTS[next(TEXTS.length)]),
      () => engine.delivers(),
      () => engine.delivers(),
      () => t.conversation.correct(),
      () => t.conversation.corrected(),
      () => t.conversation.interrupt(),
      () => t.endClip(),
      () => t.time.advance(ROOM_TAIL_MS / 2),
      () => t.answers("Bene così. Ci sono due task.", ...(next(3) === 0 ? [request(`r${next(1000)}`)] : [])),
    ];
    for (let i = 0; i < STEPS; i++) {
      await steps[next(steps.length)]();
      await settle();
    }
    return { t, engine };
  }

  /** L'utente tace, l'assistente finisce, la voce legge ciò che le resta. */
  async function fallsSilent({ t, engine }) {
    const restful = () =>
      engine.idle() && t.view().phase === "idle" && ["listening", "correcting"].includes(t.shown.phase);
    for (let i = 0; i < 100 && !restful(); i++) {
      await engine.settles();
      if (t.view().phase !== "idle") t.change({ phase: "idle" });
      await t.endClip();
      await t.time.advance(ROOM_TAIL_MS);
    }
  }

  for (const interrupt of [true, false]) {
    it(`in silenzio si spegne e rilascia il microfono (interruzione a voce: ${interrupt})`, async () => {
      for (let seed = 1; seed <= SEEDS; seed++) {
        const played = await play(seed, { interrupt });
        await fallsSilent(played);
        await endsInSilence(played.t, `sequenza ${seed}`);
      }
    });
  }
});
