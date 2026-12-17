// Suoni di notifica personalizzati: caricamento all'avvio, file scelto (salvato
// subito, come ogni scelta delle Impostazioni), registrazione da ascoltare e
// confermare, ripristino. Qui l'I/O (comandi, decodifica con Web Audio); le
// regole stanno in `lib/soundClip.ts`, lo stato della pagina in
// `stores/notifySounds.ts`, la riproduzione in `lib/notifySound.ts`. I
// salvataggi passano da `trackSave`: la conferma "Salvato" (o l'errore) è
// quella unica delle Impostazioni.

import { api } from "../../lib/tauri";
import type { CompletionNotifications } from "../../bindings/CompletionNotifications";
import type { NotifySoundKind, NotifySounds } from "../../lib/tauri";
import { errorMessage, ignoreError, report } from "../../lib/errors";
import { playBuffer, playNotifySound, setCustomSound } from "../../lib/notifySound";
import {
  SOUND_SAMPLE_RATE,
  UNDECODABLE_FILE,
  clipToMax,
  downmix,
  durationError,
  encodeWav,
  fileSizeError,
} from "../../lib/soundClip";
import { NOTIFY_SOUND_KINDS, notifySoundsStore } from "../../stores/notifySounds";
import type { SoundDraft } from "../../stores/notifySounds";
import { trackSave } from "./settingsSave";

const UNREADABLE_RECORDING = "La registrazione non è leggibile: riprova.";

/** Chiave di coda dei salvataggi dei suoni: uno dopo l'altro, nell'ordine dei clic. */
const SOUNDS_SAVE_KEY = "notify-sounds";

/**
 * Decodifica un audio e lo ricampiona a `SOUND_SAMPLE_RATE`. Un contesto
 * offline non apre il dispositivo d'uscita (nessun vincolo di autoplay).
 * `decodeAudioData` stacca il buffer che riceve: chi chiama passa una copia
 * se gli serve ancora.
 */
function decode(bytes: ArrayBuffer): Promise<AudioBuffer> {
  return new OfflineAudioContext(1, 1, SOUND_SAMPLE_RATE).decodeAudioData(bytes);
}

function copyOf(bytes: Uint8Array): ArrayBuffer {
  return bytes.slice().buffer;
}

function channelsOf(buffer: AudioBuffer): Float32Array[] {
  return Array.from({ length: buffer.numberOfChannels }, (_, i) => buffer.getChannelData(i));
}

function draftOf(samples: Float32Array): SoundDraft {
  return {
    wav: encodeWav(samples, SOUND_SAMPLE_RATE),
    durationMs: Math.round((samples.length / SOUND_SAMPLE_RATE) * 1000),
  };
}

/** Il suono salvato di `kind` nel lettore: decodificato se personalizzato, altrimenti il predefinito. */
async function installSaved(kind: NotifySoundKind, sounds: NotifySounds): Promise<void> {
  if (!sounds[kind]) {
    setCustomSound(kind, null);
    return;
  }
  try {
    setCustomSound(kind, await decode(await api.notifySoundRead(kind)));
  } catch (e) {
    // Il backend ha già scritto il motivo nel log: si suona il predefinito.
    setCustomSound(kind, null);
    ignoreError("un suono personalizzato illeggibile vale come quello predefinito")(e);
  }
}

export function setCompletionNotification(kind: keyof CompletionNotifications, enabled: boolean): Promise<boolean> {
  return trackSave(
    "salvataggio delle notifiche di completamento",
    async () => {
      const current = notifySoundsStore.getState().sounds.completion_notifications;
      const settings = await api.setCompletionNotifications({ ...current, [kind]: enabled });
      notifySoundsStore.completionSettings(settings);
    },
    SOUNDS_SAVE_KEY,
  );
}

/** All'avvio: quali suoni sono personalizzati, e i loro buffer pronti da suonare. */
export async function loadNotifySounds(): Promise<void> {
  let sounds: NotifySounds;
  try {
    sounds = await api.notifySoundsGet();
  } catch (e) {
    notifySoundsStore.loadFailed(errorMessage(e));
    report("caricamento dei suoni di notifica", e, { notify: true });
    return;
  }
  await Promise.all(NOTIFY_SOUND_KINDS.map((kind) => installSaved(kind, sounds)));
  notifySoundsStore.loaded(sounds);
}

/**
 * Salva il WAV `wav` come suono `kind` (il backend lo ricontrolla) e lo mette nel lettore. Esito nella conferma
 * unica; se non riesce, il suono e l'eventuale registrazione da confermare restano quelli di prima.
 */
async function saveWav(kind: NotifySoundKind, wav: Uint8Array): Promise<void> {
  notifySoundsStore.busy(kind);
  const ok = await trackSave(
    "salvataggio del suono di notifica",
    async () => {
      const buffer = await decode(copyOf(wav));
      const sounds = await api.notifySoundSet(kind, wav);
      setCustomSound(kind, sounds[kind] === null ? null : buffer);
      notifySoundsStore.saved(kind, sounds);
    },
    SOUNDS_SAVE_KEY,
  );
  if (!ok) notifySoundsStore.settled(kind);
}

/** Un file scelto diventa subito il suono di `kind`: deve decodificarsi e durare al più 8 secondi. */
export async function chooseSoundFile(kind: NotifySoundKind, file: File): Promise<void> {
  const sizeError = fileSizeError(file.size);
  if (sizeError) {
    notifySoundsStore.failed(kind, sizeError);
    return;
  }
  notifySoundsStore.busy(kind);
  let buffer: AudioBuffer;
  try {
    buffer = await decode(await file.arrayBuffer());
  } catch {
    // Il motivo per l'utente è uno solo: il formato non è leggibile.
    notifySoundsStore.failed(kind, UNDECODABLE_FILE);
    return;
  }
  const tooLong = durationError(buffer.duration);
  if (tooLong) {
    notifySoundsStore.failed(kind, tooLong);
    return;
  }
  await saveWav(kind, draftOf(downmix(channelsOf(buffer))).wav);
}

/** Prepara da una registrazione, tagliata a 8 secondi, il suono di `kind` da ascoltare e confermare. */
export async function prepareSoundFromRecording(kind: NotifySoundKind, recording: Blob): Promise<void> {
  notifySoundsStore.busy(kind);
  let buffer: AudioBuffer;
  try {
    buffer = await decode(await recording.arrayBuffer());
  } catch {
    notifySoundsStore.failed(kind, UNREADABLE_RECORDING);
    return;
  }
  const samples = clipToMax(downmix(channelsOf(buffer)), SOUND_SAMPLE_RATE);
  const empty = durationError(samples.length / SOUND_SAMPLE_RATE);
  if (empty) {
    notifySoundsStore.failed(kind, empty);
    return;
  }
  notifySoundsStore.draftReady(kind, draftOf(samples));
}

/** Ascolta la registrazione di `kind`, prima di confermarla. */
export async function previewDraft(kind: NotifySoundKind): Promise<void> {
  const draft = notifySoundsStore.getState().slots[kind].draft;
  if (!draft) return;
  try {
    playBuffer(await decode(copyOf(draft.wav)));
  } catch (e) {
    report("anteprima del suono", e, { notify: true });
  }
}

/** Ascolta il suono attuale di `kind` (personalizzato o predefinito). */
export function listenSound(kind: NotifySoundKind): void {
  playNotifySound(kind);
}

export function discardDraft(kind: NotifySoundKind): void {
  notifySoundsStore.draftDiscarded(kind);
}

/** Conferma la registrazione di `kind`: da qui le notifiche di quel tipo la suonano. */
export async function confirmDraft(kind: NotifySoundKind): Promise<void> {
  const draft = notifySoundsStore.getState().slots[kind].draft;
  if (!draft) return;
  await saveWav(kind, draft.wav);
}

/** Torna al suono predefinito di `kind` (il backend cancella il file). */
export async function resetSound(kind: NotifySoundKind): Promise<void> {
  notifySoundsStore.busy(kind);
  const ok = await trackSave(
    "ripristino del suono di notifica",
    async () => {
      const sounds = await api.notifySoundReset(kind);
      setCustomSound(kind, null);
      notifySoundsStore.restored(kind, sounds);
    },
    SOUNDS_SAVE_KEY,
  );
  if (!ok) notifySoundsStore.settled(kind);
}
