// L'audio del microfono verso chi ascolta, in ordine: un invio alla volta, unendo ciò che si accumula intanto. L'audio
// resta in memoria, e se chi ascolta si ferma non cresce all'infinito.

/** Byte di un invio al massimo (`AUDIO_MAX_BYTES` del backend: due secondi). */
export const UPLINK_MAX_BYTES = 64_000;
/** Audio in attesa oltre cui chi ascolta si considera fermo: otto secondi. */
const BACKLOG_MAX_BYTES = 256_000;

export type VoiceMark = "release" | "reset";

export interface UplinkDeps {
  sendAudio: (pcm: Uint8Array) => Promise<void>;
  sendSignal: (signal: VoiceMark) => Promise<void>;
  /** L'audio non arriva più: succede una volta sola. */
  onLost: (error: unknown) => void;
}

function joined(chunks: readonly Uint8Array[]): Uint8Array {
  const out = new Uint8Array(chunks.reduce((sum, chunk) => sum + chunk.length, 0));
  let at = 0;
  for (const chunk of chunks) {
    out.set(chunk, at);
    at += chunk.length;
  }
  return out;
}

export function createUplink(deps: UplinkDeps) {
  let waiting: (Uint8Array | VoiceMark)[] = [];
  let waitingBytes = 0;
  let sending = false;
  let closed = false;

  const lost = (error: unknown) => {
    if (closed) return;
    close();
    deps.onLost(error);
  };

  function close(): void {
    closed = true;
    waiting = [];
    waitingBytes = 0;
  }

  /** Il prossimo invio: un segnale, o tutto l'audio che lo precede. */
  function take(): Uint8Array | VoiceMark {
    const [first] = waiting;
    if (typeof first === "string") {
      waiting.shift();
      return first;
    }
    const chunks: Uint8Array[] = [];
    let bytes = 0;
    for (const chunk of waiting) {
      if (typeof chunk === "string" || (bytes > 0 && bytes + chunk.length > UPLINK_MAX_BYTES)) break;
      chunks.push(chunk);
      bytes += chunk.length;
    }
    waiting.splice(0, chunks.length);
    waitingBytes -= bytes;
    return joined(chunks);
  }

  async function flush(): Promise<void> {
    if (sending) return;
    sending = true;
    try {
      while (waiting.length > 0) {
        const next = take();
        await (typeof next === "string" ? deps.sendSignal(next) : deps.sendAudio(next));
      }
    } catch (e) {
      lost(e);
    } finally {
      sending = false;
    }
  }

  return {
    audio(pcm: Uint8Array): void {
      if (closed) return;
      waiting.push(pcm);
      waitingBytes += pcm.length;
      if (waitingBytes > BACKLOG_MAX_BYTES) lost(new Error("il motore di ascolto non sta al passo"));
      else void flush();
    },
    signal(signal: VoiceMark): void {
      if (closed) return;
      waiting.push(signal);
      void flush();
    },
    close,
  };
}

export type Uplink = ReturnType<typeof createUplink>;
