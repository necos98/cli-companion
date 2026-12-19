// Il microfono dell'app: uno alla volta, chiunque lo chieda (suoni di notifica,
// dettatura, conversazione a voce). Si rilascia sempre: alla fine, a un errore,
// all'annullamento e quando la finestra si chiude. L'accesso al dispositivo
// arriva da fuori (`app/microphone.ts`), così i test usano un microfono finto.

import { createStore } from "./store.ts";
import { microphoneErrorMessage } from "./soundClip.ts";

/** Com'è finita una registrazione: arriva una volta sola, a microfono già rilasciato. */
export type RecordingOutcome =
  | { kind: "finished"; recording: Blob }
  /** Motivo per l'interfaccia. */
  | { kind: "failed"; message: string }
  | { kind: "cancelled" };

export interface RecordingRequest {
  /** Dopo tanti secondi la registrazione si ferma da sola. */
  maxSeconds: number;
  /** Permesso ottenuto: il microfono sta registrando. */
  onStarted: () => void;
  onEnd: (outcome: RecordingOutcome) => void;
}

/** Una registrazione in corso o in attesa del permesso. Dopo la fine i comandi non fanno nulla. */
export interface Recording {
  /** Ferma e consegna quanto registrato; in attesa del permesso equivale ad annullare. */
  stop: () => void;
  /** Scarta tutto e rilascia il microfono. */
  cancel: () => void;
}

/** Com'è finito un ascolto: arriva una volta sola, a microfono già rilasciato. */
export type ListeningOutcome =
  | { kind: "closed" }
  /** Motivo per l'interfaccia. */
  | { kind: "failed"; message: string };

/** Un ascolto continuo, per la conversazione a voce: l'audio passa a pezzi e non si conserva. */
export interface ListeningRequest {
  onStarted: () => void;
  /** Campioni a 16 bit, 16 kHz, un canale. */
  onAudio: (samples: Int16Array) => void;
  onEnd: (outcome: ListeningOutcome) => void;
}

export interface Listening {
  close: () => void;
}

export interface MicrophoneEnv {
  supported: () => boolean;
  /** Chiede il permesso e apre il microfono. */
  open: () => Promise<MediaStream>;
  recorder: (stream: MediaStream) => MediaRecorder;
  /** Come `open`, ma togliendo dall'audio ciò che esce dalle casse. */
  openForListening: () => Promise<MediaStream>;
  /** Legge i campioni di `stream` finché non si chiama la funzione restituita. */
  capture: (stream: MediaStream, onAudio: (samples: Int16Array) => void) => Promise<() => void>;
  /** Avvisa quando la finestra si chiude; restituisce la disiscrizione. */
  onPageHide: (listener: () => void) => () => void;
  onError: (scope: string, error: unknown) => void;
}

function stopTracks(stream: MediaStream): void {
  for (const track of stream.getTracks()) track.stop();
}

const errorName = (e: unknown): string | undefined =>
  typeof e === "object" && e !== null && "name" in e ? String(e.name) : undefined;

const UNPLUGGED = "Il microfono si è scollegato: ricollega le cuffie o scegline un altro, poi riprova.";

export function createMicrophone(env: MicrophoneEnv) {
  /** Qualcuno sta registrando o aspetta il permesso. */
  const busy = createStore(false);
  /** Chi lo usa è la conversazione a voce. */
  const listening = createStore(false);

  /** Avvia una registrazione; `null` se il microfono è già in uso nell'app. */
  function record(request: RecordingRequest): Recording | null {
    if (busy.getState()) return null;
    busy.set(true);
    let ended = false;
    let stream: MediaStream | null = null;
    let recorder: MediaRecorder | null = null;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const chunks: Blob[] = [];

    const end = (outcome: RecordingOutcome) => {
      if (ended) return;
      ended = true;
      clearTimeout(timer);
      stopWatchingPage();
      if (stream) stopTracks(stream);
      busy.set(false);
      request.onEnd(outcome);
    };
    const fail = (name?: string) => end({ kind: "failed", message: microphoneErrorMessage(name) });
    const cancel = () => {
      end({ kind: "cancelled" });
      if (recorder && recorder.state !== "inactive") recorder.stop();
    };
    const stop = () => {
      if (!recorder) cancel();
      else if (recorder.state !== "inactive") recorder.stop();
    };
    const stopWatchingPage = env.onPageHide(cancel);

    const begin = async () => {
      if (!env.supported()) {
        fail("Unsupported");
        return;
      }
      let opened: MediaStream;
      try {
        opened = await env.open();
      } catch (e) {
        fail(errorName(e));
        return;
      }
      if (ended) {
        // Annullata mentre il permesso era in attesa.
        stopTracks(opened);
        return;
      }
      stream = opened;
      try {
        const current = env.recorder(opened);
        recorder = current;
        current.ondataavailable = (e) => {
          if (e.data.size > 0) chunks.push(e.data);
        };
        current.onerror = (e) => {
          env.onError("registrazione dal microfono", e);
          fail();
        };
        current.onstop = () => end({ kind: "finished", recording: new Blob(chunks, { type: current.mimeType }) });
        current.start();
      } catch (e) {
        env.onError("avvio della registrazione", e);
        fail();
        return;
      }
      timer = setTimeout(stop, request.maxSeconds * 1000);
      request.onStarted();
    };
    void begin();
    return { stop, cancel };
  }

  /** Ascolta finché qualcuno non chiude; `null` se il microfono è già in uso nell'app. */
  function listen(request: ListeningRequest): Listening | null {
    if (busy.getState()) return null;
    busy.set(true);
    listening.set(true);
    let ended = false;
    let stream: MediaStream | null = null;
    let stopCapture: (() => void) | null = null;

    const end = (outcome: ListeningOutcome) => {
      if (ended) return;
      ended = true;
      stopWatchingPage();
      stopCapture?.();
      if (stream) stopTracks(stream);
      listening.set(false);
      busy.set(false);
      request.onEnd(outcome);
    };
    const close = () => end({ kind: "closed" });
    const stopWatchingPage = env.onPageHide(close);

    const begin = async () => {
      if (!env.supported()) return end({ kind: "failed", message: microphoneErrorMessage("Unsupported") });
      try {
        const opened = await env.openForListening();
        if (ended) return stopTracks(opened);
        stream = opened;
        for (const track of opened.getTracks()) {
          track.addEventListener("ended", () => end({ kind: "failed", message: UNPLUGGED }));
        }
        const stop = await env.capture(opened, (samples) => {
          if (!ended) request.onAudio(samples);
        });
        if (ended) return stop();
        stopCapture = stop;
      } catch (e) {
        if (!ended) env.onError("apertura del microfono", e);
        return end({ kind: "failed", message: microphoneErrorMessage(errorName(e)) });
      }
      request.onStarted();
    };
    void begin();
    return { close };
  }

  return { busy, listening, record, listen };
}

export type Microphone = ReturnType<typeof createMicrophone>;
