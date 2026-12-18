// Registrazione dal microfono di un suono di notifica (App › Generale › Suoni):
// una alla volta, si ferma da sola dopo `MAX_SOUND_SECONDS`. Il microfono, con le
// sue garanzie di rilascio, è quello condiviso dell'app (`app/microphone.ts`).

import type { NotifySoundKind } from "../../lib/tauri";
import type { Recording, RecordingOutcome } from "../../lib/microphone";
import { MAX_SOUND_SECONDS } from "../../lib/soundClip";
import { notifySoundsStore } from "../../stores/notifySounds";
import { microphone } from "../microphone";
import { prepareSoundFromRecording } from "./notifySounds";

let active: Recording | null = null;

function ended(kind: NotifySoundKind, outcome: RecordingOutcome): void {
  active = null;
  notifySoundsStore.recordingStopped(kind);
  if (outcome.kind === "failed") notifySoundsStore.failed(kind, outcome.message);
  else if (outcome.kind === "finished") void prepareSoundFromRecording(kind, outcome.recording);
}

/** Avvia la registrazione di `kind`. Se il microfono non si può usare, il motivo va accanto al pulsante. */
export function startRecording(kind: NotifySoundKind): void {
  const recording = microphone.record({
    maxSeconds: MAX_SOUND_SECONDS,
    onStarted: () => notifySoundsStore.recordingStarted(kind, Date.now()),
    onEnd: (outcome) => ended(kind, outcome),
  });
  // `null`: il microfono è già in uso nell'app, e i pulsanti sono disabilitati.
  if (recording) active = recording;
}

/** Ferma la registrazione in corso e ne fa la bozza da ascoltare. */
export function stopRecording(): void {
  active?.stop();
}

/** Annulla la registrazione in corso (pagina chiusa): scarta i dati e rilascia il microfono. */
export function cancelRecording(): void {
  active?.cancel();
}
