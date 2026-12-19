// Le frasi da leggere, una dopo l'altra. Mentre se ne sente una si prepara la successiva, così fra le due non c'è
// silenzio. La voce e le casse arrivano da fuori (`app/voice`), quindi la coda si prova senza averne.

/** Frasi preparate in anticipo, oltre a quella che si sente. */
const PREPARED_AHEAD = 1;

/** Una frase pronta da sentire. */
export interface Clip {
  /** Si risolve quando è finita; `onSound`: si è sentito il primo suono. */
  play: (onSound: () => void) => Promise<void>;
}

export interface SpeechDeps {
  /** Prepara la voce di una frase. */
  synthesize: (text: string) => Promise<Clip>;
  /** Le casse: in pausa, di nuovo attive, o zitte buttando via ciò che suona. */
  pause: () => void;
  resume: () => void;
  silence: () => void;
  /** Si comincia a sentire una frase. */
  onSound: (text: string) => void;
  /** Non c'è più niente da leggere. */
  onQuiet: () => void;
  /** Una frase non si è potuta leggere: si va avanti con la prossima. */
  onError: (error: unknown) => void;
}

export interface Utterance {
  text: string;
  /** Letta fino in fondo. */
  onRead?: () => void;
  /** Non si è potuta leggere. */
  onFailed?: () => void;
  /** Quando tocca a lei non serve più: si salta. */
  obsolete?: () => boolean;
}

interface Entry extends Utterance {
  clip: Promise<Clip> | null;
}

export function createSpeechQueue(deps: SpeechDeps) {
  let queue: Entry[] = [];
  let playing = false;
  let paused = false;
  /** Le casse sono ferme a metà di una frase. */
  let suspended = false;
  /** Cresce quando la coda si butta via: ciò che finisce dopo non conta più. */
  let round = 0;
  let resumed: (() => void) | null = null;

  function prepare(): void {
    for (const entry of queue.slice(0, PREPARED_AHEAD + 1)) {
      if (entry.clip) continue;
      entry.clip = deps.synthesize(entry.text);
      // L'errore si tratta quando tocca a lei: fino ad allora non è "non gestito".
      entry.clip.catch(() => undefined);
    }
  }

  const whileNotPaused = (): Promise<void> =>
    paused ? new Promise((resolve) => (resumed = resolve)) : Promise.resolve();

  async function playAll(): Promise<void> {
    const mine = round;
    playing = true;
    while (queue.length > 0) {
      const entry = queue[0];
      if (entry.obsolete?.()) {
        queue.shift();
        continue;
      }
      prepare();
      try {
        const clip = await (entry.clip as Promise<Clip>);
        if (mine === round) await whileNotPaused();
        if (mine !== round) return;
        await clip.play(() => {
          if (mine === round) deps.onSound(entry.text);
        });
        if (mine !== round) return;
        queue.shift();
        entry.onRead?.();
      } catch (e) {
        if (mine !== round) return;
        queue.shift();
        deps.onError(e);
        entry.onFailed?.();
      }
      if (mine !== round) return;
    }
    playing = false;
    deps.onQuiet();
  }

  function unpause(): void {
    paused = false;
    if (suspended) deps.resume();
    suspended = false;
    resumed?.();
    resumed = null;
  }

  return {
    say(utterance: Utterance): void {
      queue.push({ ...utterance, clip: null });
      if (playing) prepare();
      else void playAll();
    },
    /** Sospende la lettura, anche di ciò che arriva dopo: `resume` la riprende da lì. */
    pause(): void {
      if (paused) return;
      paused = true;
      if (!playing) return;
      suspended = true;
      deps.pause();
    },
    resume(): void {
      if (paused) unpause();
    },
    /** Butta via tutto ciò che resta da leggere, anche la frase che si sente. */
    drop(): void {
      round += 1;
      queue = [];
      playing = false;
      if (paused) unpause();
      deps.silence();
    },
    /** C'è qualcosa da leggere, anche in pausa. */
    busy: (): boolean => playing,
  };
}

export type SpeechQueue = ReturnType<typeof createSpeechQueue>;
