// Segnali acustici dell'app (Web Audio, zero dipendenze). Ciascuno può essere un
// suono personalizzato dell'utente (buffer già decodificato, registrato con
// `setCustomSound` da `app/actions/notifySounds.ts`); senza, suona la sequenza
// sintetizzata.
// File volutamente senza import da Tauri: importabile dai test `node --test`.

import type { NotifySoundKind } from "../bindings/NotifySoundKind.ts";

export interface DingNote {
  /** Frequenza in Hz. */
  freq: number;
  /** Offset di inizio in secondi rispetto all'inizio del ding. */
  at: number;
  /** Durata in secondi. */
  dur: number;
}

/** Due toni discendenti (880 -> 660 Hz), durata totale sotto 0,5 s. */
export const DING_SEQUENCE: DingNote[] = [
  { freq: 880, at: 0, dur: 0.14 },
  { freq: 660, at: 0.17, dur: 0.26 },
];

/** Due toni ascendenti e piu' acuti (1047 -> 1319 Hz): "serve una risposta". */
export const ATTENTION_SEQUENCE: DingNote[] = [
  { freq: 1047, at: 0, dur: 0.1 },
  { freq: 1319, at: 0.14, dur: 0.16 },
];

export const COMPLETION_SEQUENCE: DingNote[] = [
  { freq: 523, at: 0, dur: 0.2 },
  { freq: 659, at: 0.12, dur: 0.24 },
  { freq: 784, at: 0.24, dur: 0.36 },
];

const SEQUENCES: Record<NotifySoundKind, DingNote[]> = {
  ding: DING_SEQUENCE,
  attention: ATTENTION_SEQUENCE,
  completion: COMPLETION_SEQUENCE,
};

/** Volume dei suoni personalizzati (le sequenze arrivano a 0,25 di picco). */
const CUSTOM_GAIN = 0.8;

/** Cosa suonare per un tipo di suono: il buffer personalizzato o la sequenza predefinita. */
export type SoundChoice<B> = { kind: "custom"; buffer: B } | { kind: "sequence"; sequence: DingNote[] };

/** Il suono da riprodurre per `kind`: quello personalizzato se c'è, altrimenti la sequenza sintetizzata. Puro. */
export function pickSound<B>(
  kind: NotifySoundKind,
  custom: Partial<Record<NotifySoundKind, B | null>>,
): SoundChoice<B> {
  const buffer = custom[kind];
  if (buffer !== undefined && buffer !== null) return { kind: "custom", buffer };
  return { kind: "sequence", sequence: SEQUENCES[kind] };
}

const customSounds: Partial<Record<NotifySoundKind, AudioBuffer | null>> = {};

/** Imposta (o toglie, con `null`) il suono personalizzato già decodificato di `kind`. */
export function setCustomSound(kind: NotifySoundKind, buffer: AudioBuffer | null): void {
  customSounds[kind] = buffer;
}

let sharedContext: AudioContext | null = null;

/** Suona il ding di fine lavoro. */
export function playDing(): void {
  playNotifySound("ding");
}

/** Suona il richiamo "serve una risposta" (distinto dal ding). */
export function playAttention(): void {
  playNotifySound("attention");
}

/** Suona il suono attuale di `kind`, personalizzato o predefinito. */
export function playNotifySound(kind: NotifySoundKind): void {
  const choice = pickSound(kind, customSounds);
  if (choice.kind === "custom") playBuffer(choice.buffer);
  else playSequence(choice.sequence);
}

/** Il contesto audio condiviso, creato alla prima riproduzione; `null` se l'audio non c'è. */
function audioContext(): AudioContext | null {
  if (typeof window === "undefined") return null;
  const AC =
    window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!AC) return null;
  if (!sharedContext) sharedContext = new AC();
  if (sharedContext.state === "suspended") void sharedContext.resume();
  return sharedContext;
}

/**
 * Suona un buffer decodificato (suono personalizzato o anteprima). Come le
 * sequenze, sicuro da chiamare ovunque: senza audio non fa nulla.
 */
export function playBuffer(buffer: AudioBuffer): void {
  try {
    const ctx = audioContext();
    if (!ctx) return;
    const source = ctx.createBufferSource();
    const gain = ctx.createGain();
    source.buffer = buffer;
    gain.gain.value = CUSTOM_GAIN;
    source.connect(gain);
    gain.connect(ctx.destination);
    source.start();
  } catch {
    // Audio non disponibile: nessun suono, nessun errore.
  }
}

/**
 * Sicuro da chiamare ovunque: se l'audio non e' disponibile (SSR, permessi)
 * non fa nulla invece di lanciare.
 */
function playSequence(sequence: DingNote[]): void {
  try {
    const ctx = audioContext();
    if (!ctx) return;
    const t0 = ctx.currentTime;
    for (const note of sequence) {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.value = note.freq;
      const t = t0 + note.at;
      gain.gain.setValueAtTime(0.0001, t);
      gain.gain.exponentialRampToValueAtTime(0.25, t + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, t + note.dur);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(t);
      osc.stop(t + note.dur + 0.05);
    }
  } catch {
    // Audio non disponibile: nessun ding, nessun errore.
  }
}
