// Una conversazione a voce, dall'avvio alla chiusura: chi parla adesso, quando tocca all'altro, cosa succede se si
// parlano sopra. Ascolto, voce e assistente arrivano da fuori (`app/actions/voice.ts`), così ogni caso si prova senza
// averne di veri. Tutto passa da `refresh`, che ricava la fase da ciò che sta succedendo: non si può dimenticarne una.

import type { AssistantItem } from "../../bindings/AssistantItem.ts";
import type { AssistantView } from "../../bindings/AssistantView.ts";
import type { VoiceEvent } from "../../bindings/VoiceEvent.ts";
import type { VoiceStop } from "../../bindings/VoiceStop.ts";
import { isAnswering } from "../assistant.ts";
import { errorMessage } from "../errors.ts";
import { createAnnouncements } from "./announcements.ts";
import { createConfirmation } from "./confirmation.ts";
import { createEar } from "./ear.ts";
import { decisionOf, isEcho } from "./hearing.ts";
import { createRequestOrder, openRequests } from "./openRequests.ts";
import { createReader } from "./reader.ts";
import { createSpeechQueue } from "./speechQueue.ts";
import { createTurns } from "./turns.ts";
import type { Turn } from "./turns.ts";
import type { ConversationDeps, VoicePhase } from "./types.ts";
import {
  BUSY_MICROPHONE,
  ECHO_FOUND,
  IDLE_CLOSED,
  NOTHING_TO_CONFIRM,
  STOPPED,
  TOO_SLOW,
  UPLINK_LOST,
  speechFailed,
} from "./texts.ts";

/** Attesa massima del motore: di solito è pronto in tre secondi. */
export const START_MAX_MS = 45_000;
/** Dopo tanto tempo senza parlato la conversazione si chiude e il microfono si spegne. */
export const IDLE_MAX_MS = 2 * 60_000;
/** Dopo l'ultimo suono la stanza ne rimanda ancora: ciò che si sente qui non è una risposta dell'utente. */
export const ROOM_TAIL_MS = 250;
/** Rilasciando il tasto l'ultima sillaba è ancora in arrivo. */
export const RELEASE_TAIL_MS = 200;
/** Frasi dette di recente, per riconoscere l'eco. */
const RECENT_SENTENCES = 4;

export function createConversation(deps: ConversationDeps) {
  const hold = deps.settings.mode === "hold";
  const items = (): readonly AssistantItem[] => deps.view()?.items ?? [];
  const reader = createReader(items());
  const requests = createRequestOrder(items());
  const announcements = createAnnouncements(deps, () => refresh());
  const turns = createTurns();
  let closed = false;
  let engineReady = false;
  let microphoneReady = false;
  let interruptible = deps.settings.interrupt && !hold;
  let phase: VoicePhase = "starting";
  /** La voce si sente, o si è sentita fino a un attimo fa. */
  let sounding = false;
  let tail: (() => void) | null = null;
  const recent: string[] = [];
  /** Domanda che aspetta che l'assistente si fermi. */
  let pending: string | null = null;
  let asking = false;
  /** Richiesta già decisa a voce: finché l'esito non arriva non si rilegge. */
  let decided: string | null = null;
  /** Ciò che arriva ancora è la coda di una risposta superata. */
  let muted = false;
  let correcting = false;
  let pressed = false;
  let releasing: (() => void) | null = null;
  let spokeUntil: number | null = null;
  let timer: (() => void) | null = deps.later(START_MAX_MS, () => close(TOO_SLOW));

  const speech = createSpeechQueue({
    ...deps.speech,
    onSound: (text) => {
      tail?.();
      tail = null;
      sounding = true;
      recent.push(text);
      if (recent.length > RECENT_SENTENCES) recent.shift();
      if (spokeUntil !== null) deps.measured(deps.now() - spokeUntil);
      spokeUntil = null;
      refresh();
    },
    onQuiet: () => {
      quiet();
      refresh();
    },
    onError: (e) => {
      deps.onError("voce dell'assistente", e);
      deps.show({ notice: speechFailed(errorMessage(e)) });
    },
  });
  const confirmation = createConfirmation(speech.say, (notice) => deps.show({ notice }));

  /** La voce ha smesso: per un attimo la stanza la rimanda ancora. */
  function quiet(): void {
    if (!sounding || tail) return;
    tail = deps.later(ROOM_TAIL_MS, () => {
      tail = null;
      sounding = false;
      refresh();
    });
  }

  const answering = (): boolean => isAnswering(deps.view()?.phase ?? "idle");

  function currentPhase(): VoicePhase {
    if (!engineReady || !microphoneReady) return "starting";
    if (correcting) return "correcting";
    if (turns.transcribing()) return "transcribing";
    if (turns.busy() || pressed) return "listening";
    if (speech.busy()) return sounding && !tail ? "speaking" : "thinking";
    if (pending !== null || asking || answering()) return "thinking";
    return hold ? "ready" : "listening";
  }

  function refresh(): void {
    if (closed) return;
    // Mentre l'utente parla, e finché non si sa cosa ha detto, la voce aspetta.
    if (turns.busy()) speech.pause();
    else speech.resume();
    const next = currentPhase();
    // Una richiesta si legge quando nessuno parla e la risposta che l'ha creata è finita.
    const canRead = next === "listening" || next === "ready" || next === "speaking";
    if (canRead && !turns.busy() && !pressed && !answering()) {
      const open = requests.next(items());
      if (open && open.id !== decided && !confirmation.current()) {
        requests.reading(open);
        confirmation.read(open);
        return refresh();
      }
      // Una proposta nuova si annuncia solo quando tace anche la voce e non c'è altro da decidere.
      if (next !== "speaking" && openRequests(items()).length === 0) announcements.openNext();
    }
    if (next !== "starting") {
      const listens = hold
        ? pressed || releasing !== null
        : !correcting && (interruptible || !sounding || turns.hearing());
      ear?.setOpen(listens);
      // Conta solo il tempo in cui non succede nulla: ogni altra fase lo azzera.
      const idle = (next === "listening" && !turns.busy() && !pressed) || next === "ready" || next === "correcting";
      if (next !== phase || !idle) {
        timer?.();
        timer = null;
      }
      if (idle) timer ??= deps.later(IDLE_MAX_MS, () => close(IDLE_CLOSED));
    }
    if (next !== phase) {
      phase = next;
      deps.show({ phase });
    }
  }

  function close(notice: string | null): void {
    if (closed) return;
    closed = true;
    for (const cancel of [timer, tail, releasing]) cancel?.();
    ear?.close();
    deps.stopEngine();
    speech.drop();
    deps.closeSpeech();
    deps.show({ phase: "off", notice });
    deps.onClosed();
  }

  /** Zittisce la voce; una richiesta letta a metà si rileggerà. */
  function hush(): void {
    speech.drop();
    quiet();
    confirmation.hushed();
  }

  const stopAnswer = (): void => {
    if (deps.view()?.phase === "thinking") deps.interrupt();
  };

  /** Ferma voce e risposta: ciò che ne arriva ancora non si legge. */
  function stopAll(): void {
    hush();
    if (answering()) muted = true;
    stopAnswer();
  }

  function sendPending(): void {
    if (pending === null || asking || answering()) return;
    const text = pending;
    pending = null;
    asking = true;
    muted = false;
    deps
      .ask(text)
      .catch((e: unknown) => {
        deps.onError("domanda a voce", e);
        deps.keep(text);
        if (!closed) deps.show({ notice: errorMessage(e) });
      })
      .finally(() => {
        asking = false;
        refresh();
      });
  }

  function decide(decision: "confirm" | "cancel", over: boolean): void {
    const id = over ? null : confirmation.answerable(decision);
    const open = requests.addressed(items(), confirmation.current());
    hush();
    if (open && open.id !== id && confirmation.remind(open.id)) return;
    confirmation.forget();
    if (!open) return speech.say({ text: NOTHING_TO_CONFIRM });
    // Detta troppo presto, o per un'altra richiesta: `refresh` la legge di nuovo.
    if (open.id !== id) return requests.recall(open.id);
    asking = true;
    decided = id;
    deps
      .decide(decision, id)
      .catch((e: unknown) => {
        decided = null;
        deps.onError("decisione a voce", e);
        if (!closed) speech.say({ text: errorMessage(e) });
      })
      .finally(() => {
        asking = false;
        refresh();
      });
  }

  /** L'utente ha detto qualcosa: una decisione, una domanda, o era la voce dell'assistente. */
  function understood(text: string, { over, endedAt }: Turn): void {
    const decision = decisionOf(text);
    if (decision) {
      spokeUntil = endedAt;
      deps.show({ heard: null, notice: null });
      decide(decision, over);
    } else if (over && isEcho(text, recent.join(" "))) {
      interruptible = false;
      deps.show({ interruptible, notice: ECHO_FOUND });
      speech.say({ text: ECHO_FOUND });
    } else {
      spokeUntil = endedAt;
      hush();
      confirmation.forget();
      requests.moveOn();
      muted = true;
      pending = text;
      deps.show({ heard: text, notice: null });
      stopAnswer();
      sendPending();
    }
  }

  function heard(event: VoiceEvent): void {
    if (closed) return;
    switch (event.kind) {
      case "ready":
        engineReady = true;
        break;
      case "heard":
        turns.heard(sounding);
        break;
      case "speaking":
        if (turns.speaking()) stopAnswer();
        break;
      case "dropped":
        turns.dropped();
        break;
      case "reset":
        turns.resetDone();
        break;
      case "closed":
        if (turns.ended(deps.now() - event.silence_ms)) deps.turnTone();
        break;
      case "text": {
        const turn = turns.transcribed();
        // Vuoto: era solo rumore, e la voce riprende da dove si era fermata.
        if (turn && event.text !== "") understood(event.text, turn);
        break;
      }
      case "stopped":
        return close(STOPPED[event.reason satisfies VoiceStop]);
    }
    refresh();
  }

  const ear = createEar({
    listen: deps.listen,
    sendAudio: deps.sendAudio,
    sendSignal: deps.sendSignal,
    level: deps.level,
    onStarted: () => {
      microphoneReady = true;
      refresh();
    },
    onReset: turns.resetSent,
    onFailed: close,
    onLost: (e) => {
      deps.onError("audio verso il motore di ascolto", e);
      close(UPLINK_LOST);
    },
  });

  function begin(): void {
    deps.show({ phase, heard: null, notice: null, interruptible });
    if (!ear) return close(BUSY_MICROPHONE);
    deps.startEngine(heard).then(
      () => {
        // Chiusa mentre il motore partiva: quello appena arrivato non resta acceso.
        if (closed) deps.stopEngine();
      },
      (e: unknown) => close(errorMessage(e)),
    );
  }

  function finishRelease(): void {
    releasing?.();
    releasing = null;
    ear?.release();
  }

  return {
    begin,
    close,
    /** La conversazione con l'assistente è cambiata, per la voce o per la tastiera. */
    assistantChanged(view: AssistantView): void {
      if (closed) return;
      const reading = confirmation.current();
      if (reading && !openRequests(view.items).some(({ id }) => id === reading)) {
        // Decisa altrove, o scaduta: non si legge più, una parola non la conferma e l'avviso non la riguarda.
        hush();
        confirmation.forget();
        deps.show({ notice: null });
      }
      // Interrotta dal pannello: anche la voce si ferma. Se è stata la voce ci pensa il testo capito.
      if (view.phase === "stopping" && !turns.busy() && !turns.transcribing() && pending === null) stopAll();
      const news = reader.news(view.items.filter((item) => !requests.neverTold(item)));
      if (!muted) for (const text of news) speech.say({ text });
      // La risposta superata è finita: ciò che arriva da qui in poi è nuovo.
      if (view.phase === "idle") muted = false;
      sendPending();
      refresh();
    },
    /** È arrivata, o è stata decisa, una proposta di task. */
    proposalsChanged: refresh,
    /** Ferma voce e risposta senza chiudere la conversazione. */
    interrupt(): void {
      if (closed) return;
      stopAll();
      refresh();
    },
    /** Tenendo premuto per parlare: l'utente ha premuto. */
    press(): void {
      if (closed || !hold || pressed) return;
      if (releasing) finishRelease();
      pressed = true;
      correcting = false;
      stopAll();
      refresh();
    },
    release(): void {
      if (closed || !pressed) return;
      pressed = false;
      if (phase !== "starting") {
        turns.released();
        releasing = deps.later(RELEASE_TAIL_MS, () => {
          finishRelease();
          refresh();
        });
      }
      refresh();
    },
    /** L'ultima frase capita è sbagliata: finché l'utente la riscrive non si ascolta, e ciò che ha detto non conta più. */
    correct(): void {
      if (closed || phase === "starting") return;
      correcting = true;
      pressed = false;
      releasing?.();
      releasing = null;
      ear?.reset();
      turns.discard();
      pending = null;
      stopAll();
      confirmation.forget();
      requests.moveOn();
      deps.show({ heard: null });
      refresh();
    },
    /** La correzione è partita, o l'utente ci ha ripensato. */
    corrected(): void {
      if (closed || !correcting) return;
      correcting = false;
      refresh();
    },
  };
}

export type Conversation = ReturnType<typeof createConversation>;
