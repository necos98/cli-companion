// L'ascolto di una conversazione: il microfono resta aperto, ma il suo audio arriva al motore solo quando serve.

import type { Listening, Microphone } from "../microphone.ts";
import { levelOf } from "./pcm.ts";
import { createUplink } from "./uplink.ts";
import type { UplinkDeps } from "./uplink.ts";

export interface EarDeps extends UplinkDeps {
  listen: Microphone["listen"];
  onStarted: () => void;
  /** Si è chiesto al motore di ripartire da capo: risponderà con `reset`. */
  onReset: () => void;
  /** Il microfono non si può usare, o si è scollegato. */
  onFailed: (message: string) => void;
  /** Quanto riceve il microfono, da 0 a 1. */
  level: (level: number) => void;
}

const asBytes = (samples: Int16Array): Uint8Array =>
  new Uint8Array(samples.buffer, samples.byteOffset, samples.byteLength);

/** `null`: il microfono è già in uso nell'app. */
export function createEar(deps: EarDeps) {
  const uplink = createUplink(deps);
  let open = false;
  const listening: Listening | null = deps.listen({
    onStarted: deps.onStarted,
    onAudio: (samples) => {
      deps.level(levelOf(samples));
      if (open) uplink.audio(asBytes(samples));
    },
    onEnd: (outcome) => {
      uplink.close();
      if (outcome.kind === "failed") deps.onFailed(outcome.message);
    },
  });
  if (!listening) return null;

  /** Chiude l'ascolto e butta ciò che il motore stava sentendo: senza audio un turno aperto non finirebbe mai. */
  function reset(): void {
    open = false;
    uplink.signal("reset");
    deps.onReset();
  }

  return {
    /** Apre o chiude l'ascolto. */
    setOpen(next: boolean): void {
      if (open && !next) reset();
      open = next;
    },
    reset,
    /** L'utente ha finito di parlare, tenendo premuto: il motore chiude il turno, e l'ascolto con lui. */
    release(): void {
      open = false;
      uplink.signal("release");
    },
    close(): void {
      open = false;
      uplink.close();
      listening.close();
      deps.level(0);
    },
  };
}

export type Ear = NonNullable<ReturnType<typeof createEar>>;
