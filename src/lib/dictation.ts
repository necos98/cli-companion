// Dettatura vocale nel composer: regole e testi, senza I/O. La registrazione è in
// `lib/microphone.ts`, la sequenza registra → trascrivi → inserisci in
// `lib/dictationSession.ts`, il motore nel backend (`src-tauri/src/dictation`).

import type { DictationLanguage } from "../bindings/DictationLanguage.ts";
import type { DictationModel } from "../bindings/DictationModel.ts";
import type { DictationStatus } from "../bindings/DictationStatus.ts";
import type { DictationPhase } from "../stores/dictation.ts";

/** Durata massima di una dettatura (la stessa di `src-tauri/src/dictation/audio.rs`). */
export const MAX_DICTATION_SECONDS = 5 * 60;
/** Frequenza del WAV per il motore: quella interna di Whisper. */
export const DICTATION_SAMPLE_RATE = 16_000;

/** Sotto questa durata non c'è una parola da trascrivere. */
const MIN_SECONDS = 0.3;
/** Finestra su cui si misura il volume. */
const FRAME_SECONDS = 0.03;
/** Volume efficace (circa -54 dBFS) sotto cui una finestra è silenzio: basso, per non scartare chi parla piano. */
const VOICE_RMS = 0.002;
/** Finestre sonore necessarie: uno schiocco isolato non basta. */
const MIN_VOICED_FRAMES = 5;

export const DICTATION_READY = "Dettatura pronta: premi il microfono nel composer e parla.";
export const NOTHING_HEARD = "Non ho sentito nulla: controlla il microfono e riprova.";
export const NO_WORDS = "Non ho riconosciuto parole: riprova parlando più vicino al microfono.";
export const MICROPHONE_BUSY = "Il microfono è già in uso nell'app: ferma prima l'altra registrazione.";
export const MICROPHONE_CONVERSING = "Il microfono serve alla conversazione con l'assistente: chiudila per usarlo qui.";
export const UNREADABLE_RECORDING = "La registrazione non è leggibile: riprova.";

/**
 * C'è una voce (o almeno un suono) nella registrazione? Sul silenzio Whisper
 * inventa parole: senza suono non si trascrive.
 */
export function hasSound(samples: Float32Array, sampleRate: number): boolean {
  if (samples.length < MIN_SECONDS * sampleRate) return false;
  const frame = Math.max(1, Math.round(FRAME_SECONDS * sampleRate));
  let voiced = 0;
  for (let start = 0; start + frame <= samples.length; start += frame) {
    let energy = 0;
    for (let i = start; i < start + frame; i++) energy += samples[i] * samples[i];
    if (Math.sqrt(energy / frame) >= VOICE_RMS && ++voiced >= MIN_VOICED_FRAMES) return true;
  }
  return false;
}

/**
 * Inserisce il testo dettato al cursore, senza togliere nulla: uno spazio lo
 * separa da ciò che ha accanto, se non c'è già. `caret` è la nuova posizione,
 * dopo il testo inserito.
 */
export function insertSpoken(text: string, caret: number | null, spoken: string): { text: string; caret: number } {
  const at = Math.max(0, Math.min(caret ?? text.length, text.length));
  const before = text.slice(0, at);
  const after = text.slice(at);
  const lead = before === "" || /[\s([]$/.test(before) ? "" : " ";
  const trail = after === "" || /^[\s.,;:!?)]/.test(after) ? "" : " ";
  const inserted = `${lead}${spoken}${trail}`;
  return { text: `${before}${inserted}${after}`, caret: at + inserted.length };
}

/** "1:05": minuti e secondi. */
export function formatClock(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

/** Il motore e il modello scelto ci sono: si può dettare. */
export function dictationInstalled(status: DictationStatus): boolean {
  return status.engine_installed && isModelInstalled(status, status.settings.model);
}

export function isModelInstalled(status: DictationStatus, model: DictationModel): boolean {
  return status.models.some((m) => m.model === model && m.installed);
}

/** Byte da scaricare per usare `model`: il modello e, se manca, il motore. */
export function downloadBytes(status: DictationStatus, model: DictationModel): number {
  const weights = status.models.find((m) => m.model === model && !m.installed)?.bytes ?? 0;
  return weights + (status.engine_installed ? 0 : status.engine_bytes);
}

export const MODEL_TEXTS: Record<DictationModel, { label: string; help: string }> = {
  base: { label: "Base", help: "Veloce: adatto a frasi e istruzioni." },
  small: { label: "Small", help: "Più preciso, ma circa tre volte più lento." },
};

export const LANGUAGE_LABELS: Record<DictationLanguage, string> = {
  italian: "Italiano",
  english: "Inglese",
  auto: "Rilevamento automatico",
};

export interface DictationButtonInput {
  tabId: string;
  phase: DictationPhase;
  status: DictationStatus | null;
  /** Il microfono registra per qualcuno (questa dettatura compresa). */
  microphoneBusy: boolean;
  /** Il microfono serve alla conversazione a voce con l'assistente. */
  conversing?: boolean;
  /** Il composer accetta testo. */
  writable: boolean;
}

export interface DictationButtonView {
  icon: "microphone" | "stop" | "busy";
  label: string;
  title: string;
  disabled: boolean;
}

/** Il pulsante del microfono di un tab. L'etichetta dice cosa fa il prossimo clic. */
export function dictationButton(input: DictationButtonInput): DictationButtonView {
  const { phase, status } = input;
  if (phase.kind !== "idle" && phase.tabId === input.tabId) {
    switch (phase.kind) {
      case "requesting":
        return { icon: "busy", label: "Annulla la dettatura", title: "Attesa del microfono", disabled: false };
      case "recording":
        return { icon: "stop", label: "Ferma e trascrivi", title: "Ferma e trascrivi", disabled: false };
      case "transcribing":
        return { icon: "busy", label: "Annulla la trascrizione", title: "Trascrizione in corso", disabled: false };
    }
  }
  const idle = { icon: "microphone", label: "Detta il messaggio" } as const;
  if (phase.kind !== "idle") return { ...idle, title: "Dettatura in corso in un'altra chat", disabled: true };
  if (input.conversing) return { ...idle, title: MICROPHONE_CONVERSING, disabled: true };
  if (input.microphoneBusy) return { ...idle, title: "Il microfono è in uso nell'app", disabled: true };
  if (!input.writable) return { ...idle, title: idle.label, disabled: true };
  // Attivo anche dove non si può usare: il clic mostra il motivo, leggibile anche da tastiera.
  if (status?.unavailable_reason) {
    return { ...idle, label: "Dettatura non disponibile", title: status.unavailable_reason, disabled: false };
  }
  return { ...idle, title: "Detta il messaggio: la voce si trascrive su questo PC", disabled: false };
}
