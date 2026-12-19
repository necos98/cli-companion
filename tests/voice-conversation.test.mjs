import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  IDLE_MAX_MS,
  RELEASE_TAIL_MS,
  ROOM_TAIL_MS,
  START_MAX_MS,
  createConversation,
} from "../src/lib/voice/conversation.ts";
import { ECHO_FOUND, NOTHING_TO_CONFIRM } from "../src/lib/voice/texts.ts";

const settle = () => new Promise((resolve) => setImmediate(resolve));
const SETTINGS = { mode: "dialogue", pause_ms: 700, voice: null, rate: 100, interrupt: true, global_shortcut: false };

/** Un orologio a mano. */
function clock() {
  let now = 0;
  let timers = [];
  return {
    now: () => now,
    later: (ms, run) => {
      const timer = { at: now + ms, run };
      timers.push(timer);
      return () => (timers = timers.filter((t) => t !== timer));
    },
    async advance(ms) {
      const end = now + ms;
      for (;;) {
        const next = timers.filter((t) => t.at <= end).sort((a, b) => a.at - b.at)[0];
        if (!next) break;
        now = next.at;
        timers = timers.filter((t) => t !== next);
        next.run();
        await settle();
      }
      now = end;
    },
    pending: () => timers.length,
  };
}

/** Microfono, motore, voce e assistente finti: il test fa la parte dell'utente e del modello. */
async function talk({ settings = {}, items = [], ready = true, microphone = true, engineFails, askFails } = {}) {
  const time = clock();
  const log = {
    asked: [],
    interrupts: 0,
    decided: [],
    spoken: [],
    signals: [],
    audio: 0,
    kept: [],
    measured: [],
    engineStops: 0,
    closed: 0,
    micOpen: false,
    speakerClosed: false,
    tones: 0,
  };
  const shown = {};
  let view = { enabled: true, agent: "Finto", phase: "idle", items, seq: 0 };
  let ear = null;
  let hear = null;
  let engineStarted = null;
  let finishClip = null;

  const conversation = createConversation({
    settings: { ...SETTINGS, ...settings },
    view: () => view,
    ask: async (text) => {
      if (askFails) throw new Error("Sta già rispondendo.");
      log.asked.push(text);
      change({ phase: "thinking", items: [...view.items, { kind: "user", id: `u${view.items.length}`, text }] });
    },
    keep: (text) => log.kept.push(text),
    interrupt: () => {
      log.interrupts++;
      change({ phase: "stopping" });
    },
    decide: async (decision, id) => {
      log.decided.push([decision, id]);
      const state = decision === "confirm" ? "done" : "cancelled";
      change({ items: view.items.map((i) => (i.id === id ? { ...i, state, outcome: "Messaggio inviato." } : i)) });
    },
    listen: (request) => {
      if (!microphone) return null;
      ear = request;
      log.micOpen = true;
      return { close: () => (log.micOpen = false) };
    },
    sendAudio: async (pcm) => void (log.audio += pcm.length),
    sendSignal: async (signal) => void log.signals.push(signal),
    level: () => {},
    startEngine: (onEvent) => {
      hear = onEvent;
      return new Promise((resolve, reject) => {
        if (engineFails) reject(new Error(engineFails));
        else engineStarted = resolve;
      });
    },
    stopEngine: () => log.engineStops++,
    speech: {
      synthesize: async (text) => ({
        play: (onSound) =>
          new Promise((resolve) => {
            log.spoken.push(text);
            finishClip = resolve;
            onSound();
          }),
      }),
      pause: () => log.spoken.push("[pausa]"),
      resume: () => log.spoken.push("[riprende]"),
      silence: () => finishClip?.(),
    },
    closeSpeech: () => (log.speakerClosed = true),
    turnTone: () => log.tones++,
    later: time.later,
    now: time.now,
    show: (patch) => Object.assign(shown, patch),
    measured: (ms) => log.measured.push(ms),
    onError: () => {},
    onClosed: () => log.closed++,
  });

  function change(patch) {
    view = { ...view, ...patch, seq: view.seq + 1 };
    conversation.assistantChanged(view);
  }
  const api = {
    conversation,
    log,
    shown,
    time,
    change,
    hear: (event) => hear(event),
    engineStarted: () => engineStarted(),
    unplug: (message) => ear.onEnd({ kind: "failed", message }),
    /** Un pezzo di audio dal microfono; dice se è arrivato al motore. */
    async sends() {
      const before = log.audio;
      ear.onAudio(new Int16Array(512));
      await settle();
      return log.audio > before;
    },
    /** L'utente dice `text`; `ms`: quanto dura. */
    async says(text, ms = 1000) {
      hear({ kind: "heard" });
      hear({ kind: "speaking" });
      await time.advance(ms);
      // L'assistente interrotto si ferma davvero.
      if (view.phase === "stopping") change({ phase: "idle" });
      hear({ kind: "closed", silence_ms: 700 });
      hear({ kind: "text", text });
      await settle();
    },
    /** L'assistente risponde `text`, con eventuali altri elementi. */
    async answers(text, ...others) {
      const answer = { kind: "answer", id: `a${view.items.length}`, text, streaming: false };
      change({ phase: "idle", items: [...view.items, answer, ...others] });
      await settle();
    },
    /** Finisce la frase che si sente. */
    async endClip() {
      finishClip();
      await settle();
    },
    /** Si sente tutto fino in fondo, e la stanza torna zitta. */
    async listenAll() {
      for (let i = 0; i < 20 && shown.phase === "speaking"; i++) await api.endClip();
      await time.advance(ROOM_TAIL_MS);
      await settle();
    },
  };
  conversation.begin();
  if (ready && ear) {
    ear.onStarted();
    engineStarted?.();
    hear({ kind: "ready" });
    await settle();
  }
  return api;
}

const request = (id = "r1", state = "open") => ({
  kind: "request",
  id,
  request: { title: "Scrivi a una sessione", recipient: "Alfa", context: null, content: "Esegui i test." },
  state,
  outcome: null,
  expires_at: 0,
});

describe("turni", () => {
  it("cinque scambi dopo un solo avvio, senza toccare nulla", async () => {
    const t = await talk();
    for (let i = 1; i <= 5; i++) {
      assert.equal(t.shown.phase, "listening");
      await t.says(`Domanda ${i}`);
      assert.equal(t.shown.phase, "thinking");
      await t.answers(`Risposta ${i}.`);
      assert.equal(t.shown.phase, "speaking");
      await t.listenAll();
    }
    assert.deepEqual(
      t.log.asked,
      [1, 2, 3, 4, 5].map((i) => `Domanda ${i}`),
    );
    assert.deepEqual(
      t.log.spoken,
      [1, 2, 3, 4, 5].map((i) => `Risposta ${i}.`),
    );
    assert.equal(t.shown.phase, "listening");
    assert.equal(t.log.tones, 5);
  });

  it("ogni fase si vede: prepara, ascolta, trascrive, pensa, parla", async () => {
    const t = await talk({ ready: false });
    assert.equal(t.shown.phase, "starting");
    const u = await talk();
    assert.equal(u.shown.phase, "listening");
    u.hear({ kind: "heard" });
    assert.equal(u.shown.phase, "listening");
    u.hear({ kind: "closed", silence_ms: 700 });
    assert.equal(u.shown.phase, "transcribing");
    u.hear({ kind: "text", text: "Ciao" });
    await settle();
    assert.equal(u.shown.phase, "thinking");
    assert.equal(u.shown.heard, "Ciao");
  });

  it("rumore e silenzio non mandano nulla", async () => {
    const t = await talk();
    t.hear({ kind: "heard" });
    t.hear({ kind: "dropped" });
    await t.says("");
    assert.deepEqual([t.log.asked, t.shown.phase], [[], "listening"]);
  });

  it("la risposta si legge a frasi, senza aspettare la fine", async () => {
    const t = await talk();
    await t.says("Come va?");
    const growing = (text) => ({ items: [{ kind: "answer", id: "a", text, streaming: true }] });
    t.change(growing("Bene. Ci so"));
    await settle();
    assert.deepEqual(t.log.spoken, ["Bene."]);
    assert.equal(t.shown.phase, "speaking");
    t.change(growing("Bene. Ci sono due task. "));
    await t.endClip();
    assert.deepEqual(t.log.spoken, ["Bene.", "Ci sono due task."]);
  });

  it("misura dalla fine della frase al primo suono", async () => {
    const t = await talk();
    await t.says("Come va?");
    await t.time.advance(900);
    await t.answers("Bene. Tutto fermo.");
    assert.deepEqual(t.log.measured, [1600]);
  });

  it("una domanda che non parte resta scritta e si torna ad ascoltare", async () => {
    const t = await talk({ askFails: true });
    await t.says("Come va?");
    assert.deepEqual(t.log.kept, ["Come va?"]);
    assert.deepEqual([t.shown.phase, t.shown.notice], ["listening", "Sta già rispondendo."]);
  });
});

describe("interruzione", () => {
  it("parlando sopra, voce e generazione si fermano e vale la nuova frase", async () => {
    const t = await talk();
    await t.says("Raccontami tutto");
    const answer = { kind: "answer", id: "a", text: "Prima frase. Seconda frase. ", streaming: true };
    t.change({ items: [answer] });
    await settle();
    t.hear({ kind: "heard" });
    assert.equal(t.log.spoken.at(-1), "[pausa]");
    t.hear({ kind: "speaking" });
    assert.equal(t.log.interrupts, 1);
    t.hear({ kind: "closed", silence_ms: 700 });
    t.hear({ kind: "text", text: "Fermati, apri Alfa" });
    // L'assistente si sta ancora fermando: la domanda aspetta.
    assert.equal(t.log.asked.length, 1);
    t.change({ phase: "idle", items: [{ ...answer, text: `${answer.text}Terza frase.`, streaming: false }] });
    await settle();
    assert.deepEqual(t.log.asked, ["Raccontami tutto", "Fermati, apri Alfa"]);
    assert.ok(!t.log.spoken.some((s) => s.startsWith("Seconda") || s.startsWith("Terza")), String(t.log.spoken));
  });

  it("un rumore sopra la voce la sospende e basta", async () => {
    const t = await talk();
    await t.says("Come va?");
    await t.answers("Prima. Seconda.");
    t.hear({ kind: "heard" });
    t.hear({ kind: "dropped" });
    await t.listenAll();
    assert.deepEqual(t.log.spoken, ["Prima.", "[pausa]", "[riprende]", "Seconda."]);
    assert.equal(t.log.asked.length, 1);
  });

  it("la voce dell'assistente non diventa un messaggio, e da lì ascolta solo a voce finita", async () => {
    const t = await talk();
    await t.says("Come va?");
    await t.answers("Ci sono due task in attesa. Il primo è di Alfa.");
    await t.says("ci sono due task in attesa");
    assert.equal(t.log.asked.length, 1);
    assert.deepEqual([t.shown.interruptible, t.shown.notice], [false, ECHO_FOUND]);
    assert.equal(await t.sends(), false);
    await t.listenAll();
    assert.ok(t.log.spoken.includes("Il primo è di Alfa.") && t.log.spoken.includes(ECHO_FOUND));
    assert.equal(await t.sends(), true);
  });

  it("senza interruzione a voce, mentre parla l'audio non arriva al motore", async () => {
    const t = await talk({ settings: { interrupt: false } });
    assert.equal(await t.sends(), true);
    await t.says("Come va?");
    await t.answers("Bene.");
    assert.equal(await t.sends(), false);
    await t.endClip();
    // La stanza rimanda ancora la voce per un attimo.
    assert.equal(await t.sends(), false);
    await t.time.advance(ROOM_TAIL_MS);
    const resets = t.log.signals.length;
    assert.equal(await t.sends(), true);
    assert.deepEqual(t.log.signals.slice(resets - 1), ["reset"]);
  });

  it("il pulsante ferma voce e risposta senza chiudere la conversazione", async () => {
    const t = await talk();
    await t.says("Come va?");
    t.change({ items: [{ kind: "answer", id: "a", text: "Prima. Seconda. ", streaming: true }] });
    await settle();
    t.conversation.interrupt();
    // Il pezzo che stava arrivando non si legge; la prossima risposta sì.
    t.change({ items: [{ kind: "answer", id: "a", text: "Prima. Seconda. Ter", streaming: false }] });
    t.change({ phase: "idle" });
    await t.time.advance(ROOM_TAIL_MS);
    assert.deepEqual([t.log.interrupts, t.shown.phase, t.log.spoken], [1, "listening", ["Prima."]]);
    await t.answers("Nuova.");
    assert.equal(t.log.spoken.at(-1), "Nuova.");
  });

  it("interrompere dal pannello ferma anche la voce", async () => {
    const t = await talk();
    await t.says("Come va?");
    t.change({ items: [{ kind: "answer", id: "a", text: "Prima. Seconda. ", streaming: true }] });
    await settle();
    t.change({ phase: "stopping" });
    t.change({ items: [{ kind: "answer", id: "a", text: "Prima. Seconda. Ter", streaming: false }] });
    t.change({ phase: "idle" });
    await t.time.advance(ROOM_TAIL_MS);
    assert.deepEqual([t.shown.phase, t.log.spoken], ["listening", ["Prima."]]);
  });
});

describe("conferme a voce", () => {
  const asked = async () => {
    const t = await talk();
    await t.says("Scrivi ad Alfa di eseguire i test");
    await t.answers("È pronta.", request());
    return t;
  };

  it("legge destinatario e contenuto, ed esegue solo dopo «conferma»", async () => {
    const t = await asked();
    await t.listenAll();
    const spoken = t.log.spoken.join(" ");
    assert.ok(spoken.includes("Alfa") && spoken.includes("Esegui i test."), spoken);
    assert.deepEqual(t.log.decided, []);
    await t.says("Conferma.");
    assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
    assert.equal(t.log.asked.length, 1);
    assert.equal(t.log.spoken.at(-1), "Messaggio inviato.");
  });

  it("«annulla» la annulla", async () => {
    const t = await asked();
    await t.listenAll();
    await t.says("Annulla");
    assert.deepEqual(t.log.decided, [["cancel", "r1"]]);
  });

  it("qualunque altra frase va all'assistente e non conferma; poi la richiesta si rilegge", async () => {
    const t = await asked();
    await t.listenAll();
    await t.says("Sì, va bene");
    assert.deepEqual(t.log.decided, []);
    assert.equal(t.log.asked.at(-1), "Sì, va bene");
    // Non ancora riletta: la parola non vale per ciò che l'utente ha sentito prima.
    const before = t.log.spoken.length;
    await t.answers("Dimmi tu.");
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, []);
    await t.listenAll();
    assert.ok(t.log.spoken.slice(before).join(" ").includes("Destinatario: Alfa"));
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
  });

  it("non vale ciò che si è sentito mentre l'assistente parlava", async () => {
    const t = await asked();
    await t.endClip();
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, []);
    // Nemmeno subito dopo l'ultima parola: può essere la sua voce nella stanza.
    while (t.shown.phase === "speaking" && t.log.spoken.at(-1) !== "Di' conferma, oppure annulla.") await t.endClip();
    await t.endClip();
    await t.says("Conferma", 10);
    assert.deepEqual(t.log.decided, []);
    assert.equal(t.log.asked.length, 1);
  });

  it("decisa con il pulsante: smette di leggerla e la parola non vale più", async () => {
    const t = await asked();
    await t.endClip();
    t.change({ items: [{ ...request("r1", "cancelled"), outcome: "Annullata." }] });
    await t.listenAll();
    assert.ok(!t.log.spoken.includes("Di' conferma, oppure annulla."));
    await t.says("Conferma");
    assert.deepEqual([t.log.decided, t.log.spoken.at(-1)], [[], NOTHING_TO_CONFIRM]);
  });

  it("due richieste si decidono una alla volta, ognuna dopo averla sentita", async () => {
    const t = await talk();
    await t.says("Scrivi a tutti e due");
    await t.answers("Pronte.", request("r1"), request("r2"));
    await t.listenAll();
    await t.says("Conferma");
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [["confirm", "r1"]]);
    await t.listenAll();
    await t.says("Conferma");
    assert.deepEqual(t.log.decided, [
      ["confirm", "r1"],
      ["confirm", "r2"],
    ]);
  });
});

describe("tenendo premuto per parlare", () => {
  it("ascolta solo mentre si preme, e rilasciando finisce la frase", async () => {
    const t = await talk({ settings: { mode: "hold" } });
    assert.equal(t.shown.phase, "ready");
    assert.equal(await t.sends(), false);
    t.conversation.press();
    assert.equal(t.shown.phase, "listening");
    assert.equal(await t.sends(), true);
    t.conversation.release();
    assert.equal(t.shown.phase, "transcribing");
    // L'ultima sillaba passa ancora.
    assert.equal(await t.sends(), true);
    await t.time.advance(RELEASE_TAIL_MS);
    assert.equal(t.log.signals.at(-1), "release");
    assert.equal(await t.sends(), false);
    t.hear({ kind: "closed", silence_ms: 0 });
    t.hear({ kind: "text", text: "Come va?" });
    await settle();
    assert.deepEqual(t.log.asked, ["Come va?"]);
  });

  it("premendo mentre parla la zittisce; senza parole si torna ad aspettare", async () => {
    const t = await talk({ settings: { mode: "hold" } });
    t.change({ items: [{ kind: "answer", id: "a", text: "Prima. Seconda.", streaming: false }] });
    await settle();
    t.conversation.press();
    t.conversation.release();
    await t.time.advance(RELEASE_TAIL_MS + ROOM_TAIL_MS);
    t.hear({ kind: "dropped" });
    assert.deepEqual([t.log.spoken, t.shown.phase], [["Prima."], "ready"]);
  });
});

describe("correzione", () => {
  it("mentre si corregge non ascolta e non legge la risposta superata", async () => {
    const t = await talk();
    await t.says("Apri panca china");
    t.conversation.correct();
    assert.equal(t.shown.phase, "correcting");
    assert.equal(await t.sends(), false);
    t.change({ phase: "idle", items: [{ kind: "answer", id: "a", text: "Non trovo.", streaming: false }] });
    await settle();
    assert.deepEqual(t.log.spoken, []);
    t.conversation.corrected();
    assert.equal(t.shown.phase, "listening");
    assert.equal(await t.sends(), true);
    await t.answers("Aperta.");
    assert.deepEqual(t.log.spoken, ["Aperta."]);
  });
});

describe("chiusura e errori", () => {
  const released = (t, text) => {
    assert.equal(t.shown.phase, "off");
    assert.match(String(t.shown.notice), text);
    assert.deepEqual([t.log.micOpen, t.log.speakerClosed, t.log.closed], [false, true, 1]);
    assert.ok(t.log.engineStops >= 1);
    assert.equal(t.time.pending(), 0, "nessun timer resta acceso");
  };

  it("dopo due minuti di silenzio si chiude da sola; il tempo della risposta non conta", async () => {
    const t = await talk();
    await t.time.advance(IDLE_MAX_MS - 1);
    await t.says("Come va?");
    await t.time.advance(IDLE_MAX_MS * 2);
    assert.equal(t.shown.phase, "thinking");
    await t.answers("Bene.");
    await t.listenAll();
    // Il conto riparte dalla fine della voce: `listenAll` ne ha già consumato un po'.
    await t.time.advance(IDLE_MAX_MS - ROOM_TAIL_MS - 1);
    assert.equal(t.shown.phase, "listening");
    await t.time.advance(1);
    released(t, /silenzio/);
  });

  it("microfono in uso, negato o scollegato", async () => {
    released(
      await talk({ microphone: false }).then((t) => {
        // Non è mai stato aperto: non c'è un motore da avviare.
        t.log.micOpen = false;
        return t;
      }),
      /già in uso/,
    );
    const t = await talk();
    t.unplug("Il microfono si è scollegato.");
    released(t, /scollegato/);
  });

  it("il motore non parte, non è mai pronto, si perde o il PC si blocca", async () => {
    const broken = await talk({ ready: false, engineFails: "componenti alterati" });
    await settle();
    released(broken, /alterati/);
    const slow = await talk({ ready: false });
    await slow.time.advance(START_MAX_MS);
    released(slow, /in tempo/);
    for (const [reason, text] of [
      ["engine_lost", /Riavvia/],
      ["locked", /bloccato/],
    ]) {
      const t = await talk();
      t.hear({ kind: "stopped", reason });
      released(t, text);
    }
  });

  it("chiusa mentre il motore parte, quello che arriva dopo si spegne", async () => {
    const t = await talk({ ready: false });
    t.conversation.close(null);
    const stops = t.log.engineStops;
    t.engineStarted();
    await settle();
    assert.equal(t.log.engineStops, stops + 1);
  });

  it("dopo la chiusura niente parla, ascolta o chiede", async () => {
    const t = await talk();
    await t.says("Come va?");
    t.conversation.close(null);
    await t.answers("Bene.");
    t.hear({ kind: "text", text: "Altro" });
    for (const act of ["press", "release", "interrupt", "correct", "corrected"]) t.conversation[act]();
    await settle();
    assert.deepEqual([t.log.spoken, t.log.asked, t.shown.phase], [[], ["Come va?"], "off"]);
  });
});
