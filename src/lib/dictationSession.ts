// La sequenza di una dettatura: registra → decodifica → trascrivi → inserisci
// nella bozza del tab da cui è partita. Una alla volta in tutta l'app. Microfono,
// motore e bozze arrivano da fuori (`app/actions/dictation.ts`), così la sequenza
// si prova senza averne di veri. Il testo non si invia mai da solo.

import { errorMessage } from "./errors.ts";
import {
  DICTATION_SAMPLE_RATE,
  MAX_DICTATION_SECONDS,
  MICROPHONE_BUSY,
  NO_WORDS,
  NOTHING_HEARD,
  UNREADABLE_RECORDING,
  hasSound,
} from "./dictation.ts";
import type { Microphone, Recording, RecordingOutcome } from "./microphone.ts";
import { clipSamples, encodeWav } from "./soundClip.ts";
import type { DictationStore } from "../stores/dictation.ts";

export interface DictationDeps {
  store: DictationStore;
  record: Microphone["record"];
  /** I campioni mono della registrazione, a `DICTATION_SAMPLE_RATE`. */
  decode: (recording: Blob) => Promise<Float32Array>;
  transcribe: (wav: Uint8Array) => Promise<string>;
  cancelTranscription: () => void;
  /** Il motore ha rifiutato la trascrizione: lo stato installato può essere cambiato. */
  onEngineFailure: () => void;
  tabExists: (tabId: string) => boolean;
  /** Mette il testo nella bozza del tab, al cursore. */
  insert: (tabId: string, text: string) => void;
  now: () => number;
}

/** Una dettatura: smette di contare appena è annullata o finita. */
interface Run {
  tabId: string;
  recording: Recording | null;
}

export function createDictation(deps: DictationDeps) {
  const { store } = deps;
  let current: Run | null = null;

  const fail = (run: Run, message: string) => {
    if (current !== run) return;
    current = null;
    store.failed(run.tabId, message);
  };

  async function transcribe(run: Run, recording: Blob): Promise<void> {
    store.phaseChanged({ kind: "transcribing", tabId: run.tabId });
    let samples: Float32Array;
    try {
      samples = await deps.decode(recording);
    } catch {
      // Il motivo per l'utente è uno solo: la registrazione non si legge.
      fail(run, UNREADABLE_RECORDING);
      return;
    }
    if (current !== run) return;
    if (!hasSound(samples, DICTATION_SAMPLE_RATE)) {
      fail(run, NOTHING_HEARD);
      return;
    }
    const clipped = clipSamples(samples, DICTATION_SAMPLE_RATE, MAX_DICTATION_SECONDS);
    let text: string;
    try {
      text = await deps.transcribe(encodeWav(clipped, DICTATION_SAMPLE_RATE));
    } catch (e) {
      if (current === run) deps.onEngineFailure();
      fail(run, errorMessage(e));
      return;
    }
    if (current !== run) return;
    if (text === "") {
      fail(run, NO_WORDS);
      return;
    }
    current = null;
    store.ended();
    if (deps.tabExists(run.tabId)) deps.insert(run.tabId, text);
  }

  function recordingEnded(run: Run, outcome: RecordingOutcome): void {
    run.recording = null;
    if (current !== run) return;
    if (outcome.kind === "finished") {
      void transcribe(run, outcome.recording);
    } else if (outcome.kind === "failed") {
      fail(run, outcome.message);
    } else {
      current = null;
      store.ended();
    }
  }

  /** Comincia a registrare per il tab; con una dettatura già in corso non fa nulla. */
  function start(tabId: string): void {
    if (current) return;
    const run: Run = { tabId, recording: null };
    current = run;
    store.phaseChanged({ kind: "requesting", tabId });
    run.recording = deps.record({
      maxSeconds: MAX_DICTATION_SECONDS,
      onStarted: () => store.phaseChanged({ kind: "recording", tabId, since: deps.now() }),
      onEnd: (outcome) => recordingEnded(run, outcome),
    });
    if (!run.recording) fail(run, MICROPHONE_BUSY);
  }

  /** Ferma la registrazione e la trascrive. */
  function stop(): void {
    current?.recording?.stop();
  }

  /** Annulla la dettatura in corso, in qualunque fase: nessun testo arriva nella bozza. */
  function cancel(): void {
    const run = current;
    if (!run) return;
    current = null;
    store.ended();
    if (run.recording) run.recording.cancel();
    else deps.cancelTranscription();
  }

  return {
    start,
    stop,
    cancel,
    /**
     * La chat del tab non è più in vista: il microfono non resta aperto senza che si veda.
     * Ciò che è stato detto si trascrive e arriva nella bozza.
     */
    hidden: (tabId: string): void => {
      if (current?.tabId === tabId) stop();
    },
    /** Il tab è stato chiuso: la sua dettatura si scarta. */
    tabClosed: (tabId: string): void => {
      if (current?.tabId === tabId) cancel();
      store.problemDismissed(tabId);
    },
  };
}
