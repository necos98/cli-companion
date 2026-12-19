// Le parole della conversazione a voce: ciò che si legge nell'app e ciò che dice l'app.

import type { VoiceStop } from "../../bindings/VoiceStop.ts";
import type { VoicePhase } from "./types.ts";

export const BUSY_MICROPHONE = "Il microfono è già in uso nell'app: ferma prima l'altra registrazione.";
export const TOO_SLOW = "L'ascolto non è partito in tempo: riprova.";
export const IDLE_CLOSED = "Conversazione chiusa dopo due minuti di silenzio: il microfono è spento.";
export const UPLINK_LOST = "L'ascolto si è fermato: il microfono è spento. Riavvia la conversazione.";
export const NOTHING_TO_CONFIRM = "Non c'è niente da confermare.";
export const REQUEST_UNREAD =
  "Non sono riuscito a leggerti tutta la richiesta, quindi a voce non puoi confermarla: usa i pulsanti nel pannello.";
/** Letta, ma non per intero: prende il posto dell'invito a dire "conferma". */
export const REQUEST_PARTLY_READ =
  "Non ti ho letto tutta la richiesta: per confermarla usa i pulsanti nel pannello. A voce puoi solo annullarla.";
export const ECHO_FOUND =
  "Sento la mia voce dalle casse: da ora ascolto solo quando ho finito di parlare. Con le cuffie puoi interrompermi.";

export const STOPPED: Record<VoiceStop, string> = {
  locked: "Il PC è stato bloccato: la conversazione è chiusa e il microfono è spento.",
  engine_lost: UPLINK_LOST,
};

export const speechFailed = (why: string): string => `${why} Le risposte restano scritte nel pannello.`;

/** Cosa sta succedendo, in due parole. */
export const PHASE_LABELS: Record<VoicePhase, string> = {
  off: "Microfono spento",
  starting: "Si prepara…",
  listening: "In ascolto",
  ready: "Tieni premuto per parlare",
  transcribing: "Sta trascrivendo…",
  thinking: "Sta pensando…",
  speaking: "Sta parlando",
  correcting: "In pausa: correggi e invia",
};
