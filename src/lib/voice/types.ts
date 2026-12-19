// Ciò che una conversazione a voce mostra e ciò che le serve da fuori.

import type { AssistantView } from "../../bindings/AssistantView.ts";
import type { VoiceEvent } from "../../bindings/VoiceEvent.ts";
import type { VoiceSettings } from "../../bindings/VoiceSettings.ts";
import type { AnnouncementsDeps } from "./announcements.ts";
import type { EarDeps } from "./ear.ts";
import type { SpeechDeps } from "./speechQueue.ts";

export type VoicePhase =
  | "off"
  | "starting"
  | "listening"
  /** Tenendo premuto per parlare: aspetta che l'utente prema. */
  | "ready"
  | "transcribing"
  | "thinking"
  | "speaking"
  /** L'utente corregge ciò che l'app ha capito: non si ascolta. */
  | "correcting";

/** Ciò che si vede della conversazione. */
export interface VoiceShown {
  phase: VoicePhase;
  /** L'ultima cosa capita, finché si può correggere. */
  heard: string | null;
  /** Cosa è successo, se l'utente deve saperlo. */
  notice: string | null;
  /** Si può interrompere l'assistente parlando. */
  interruptible: boolean;
}

export interface ConversationDeps
  extends Pick<EarDeps, "listen" | "sendAudio" | "sendSignal" | "level">, AnnouncementsDeps {
  settings: VoiceSettings;
  /** La conversazione con l'assistente, com'è adesso. */
  view: () => AssistantView | null;
  ask: (text: string) => Promise<void>;
  /** Una domanda non è partita: il testo non si perde. */
  keep: (text: string) => void;
  interrupt: () => void;
  decide: (decision: "confirm" | "cancel", id: string) => Promise<void>;
  startEngine: (onEvent: (event: VoiceEvent) => void) => Promise<void>;
  stopEngine: () => void;
  speech: Pick<SpeechDeps, "synthesize" | "pause" | "resume" | "silence">;
  closeSpeech: () => void;
  /** Un suono breve: l'app ha capito che la frase è finita. */
  turnTone: () => void;
  later: (ms: number, run: () => void) => () => void;
  now: () => number;
  show: (patch: Partial<VoiceShown>) => void;
  /** Dalla fine della frase dell'utente al primo suono della risposta. */
  measured: (ms: number) => void;
  onClosed: () => void;
}
