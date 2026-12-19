// Microfono, motore di ascolto, voce e assistente finti, per provare una conversazione a voce senza averne di veri.

import { ROOM_TAIL_MS, createConversation } from "../../src/lib/voice/conversation.ts";

/** Frasi di una lettura: oltre, la voce non finirebbe mai. */
const CLIPS_MAX = 60;
export const settle = () => new Promise((resolve) => setImmediate(resolve));
/** L'orologio del backend quando comincia la conversazione. */
export const STARTED_AT = 1_000_000;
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

/**
 * Microfono, motore, voce e assistente finti: il test fa la parte dell'utente e del modello.
 */
export async function talk({
  settings = {},
  items = [],
  ready = true,
  microphone = true,
  engineFails,
  askFails,
  /** Le proposte di task già da decidere. */
  proposals = [],
  /** Cosa fa il backend quando gli si chiede di annunciare una proposta: di solito apre la richiesta. */
  onAnnounce = (proposal, open) => open(proposal),
  /** Le frasi che la voce non riesce a leggere. */
  unspeakable = () => false,
  /** Come risponde il motore a un segnale: di solito dice subito che è ripartito da capo. */
  onSignal = (signal, event) => signal === "reset" && event({ kind: "reset" }),
} = {}) {
  const time = clock();
  const log = {
    asked: [],
    interrupts: 0,
    decided: [],
    announced: [],
    errors: [],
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
    proposals: () => proposals,
    startedAt: STARTED_AT,
    announce: async (proposal) => {
      log.announced.push(proposal.id);
      await onAnnounce(proposal, ({ id }) => change({ items: [...view.items, announcement(id)] }));
    },
    listen: (request) => {
      if (!microphone) return null;
      ear = request;
      log.micOpen = true;
      return { close: () => (log.micOpen = false) };
    },
    sendAudio: async (pcm) => void (log.audio += pcm.length),
    sendSignal: async (signal) => {
      log.signals.push(signal);
      // Il motore è un altro processo: la risposta non arriva mai mentre si manda il segnale.
      await null;
      onSignal(signal, hear);
    },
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
      synthesize: async (text) => {
        if (unspeakable(text)) throw new Error("voce assente");
        return {
          play: (onSound) =>
            new Promise((resolve) => {
              log.spoken.push(text);
              finishClip = resolve;
              onSound();
            }),
        };
      },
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
    onError: (scope) => log.errors.push(scope),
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
    view: () => view,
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
    /** Le proposte da decidere adesso sono queste. */
    async pending(...now) {
      proposals = now;
      conversation.proposalsChanged();
      await settle();
    },
    /** La richiesta `id` finisce così. */
    async closes(id, state, outcome = null) {
      change({ items: view.items.map((item) => (item.id === id ? { ...item, state, outcome } : item)) });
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
      finishClip?.();
      await settle();
    },
    /** Si sente tutto fino in fondo, e la stanza torna zitta. */
    async listenAll() {
      for (let i = 0; i < CLIPS_MAX && shown.phase === "speaking"; i++) await api.endClip();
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

export const request = (id = "r1", state = "open") => ({
  kind: "request",
  id,
  request: { title: "Scrivi a una sessione", recipient: "Alfa", context: null, content: "Esegui i test." },
  state,
  outcome: null,
  expires_at: 0,
});

/** Una proposta di task arrivata a conversazione già cominciata. */
export const proposal = (id, createdAt = STARTED_AT + 1) => ({ workspaceId: "w1", id, createdAt });

/** La richiesta con cui il backend annuncia la proposta `id`. */
export const announcement = (id) => {
  const base = request(`r-${id}`);
  const parts = {
    title: "Accettare la proposta",
    proposed_tasks: [{ title: `Lavoro ${id}`, summary: "Una sintesi." }],
  };
  return { ...base, request: { ...base.request, ...parts }, announced: true };
};
