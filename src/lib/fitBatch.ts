// Ridimensionamento dei terminali a gruppi. Adattarne uno vuol dire misurare il suo riquadro e poi riscriverne il DOM:
// fatto uno alla volta, con molti terminali ogni misura ricalcola l'impaginazione appena invalidata dal precedente.
// Qui prima si misurano tutti, poi si applicano le misure. Logica pura: orologio, attese e fotogrammi sono iniettati.

export interface TerminalSize {
  cols: number;
  rows: number;
}

export interface FitTarget {
  /** La misura del riquadro; `null` = ora non si può (nascosto, sessione non ancora aperta, smontato). */
  measure: () => TerminalSize | null;
  apply: (size: TerminalSize) => void;
}

export interface FitBatchDeps {
  /** Esegue al prossimo fotogramma. */
  frame: (run: () => void) => void;
  wait: (run: () => void, ms: number) => void;
  now: () => number;
  onError: (err: unknown) => void;
}

/**
 * Distanza minima fra due passate (ms). Mentre si trascina il bordo della finestra ogni passata manda una nuova misura
 * a ogni CLI, che ridisegna tutto lo schermo: bastano poche al secondo. L'ultima misura si applica sempre.
 */
export const FIT_INTERVAL_MS = 100;

export function createFitBatch({ frame, wait, now, onError }: FitBatchDeps) {
  const pending = new Set<FitTarget>();
  let planned = false;
  let lastRun = Number.NEGATIVE_INFINITY;

  const attempt = <T>(run: () => T): T | null => {
    try {
      return run();
    } catch (err) {
      onError(err);
      return null;
    }
  };

  const flush = (): void => {
    planned = false;
    lastRun = now();
    const targets = [...pending];
    pending.clear();
    const sizes = targets.map((target) => attempt(target.measure));
    targets.forEach((target, i) => {
      const size = sizes[i];
      if (size !== null) attempt(() => target.apply(size));
    });
  };

  return {
    /** Riadatta `target` alla prossima passata; chiesto più volte prima di allora conta una volta. */
    schedule(target: FitTarget): void {
      pending.add(target);
      if (planned) return;
      planned = true;
      const left = lastRun + FIT_INTERVAL_MS - now();
      if (left > 0) wait(() => frame(flush), left);
      else frame(flush);
    },
    cancel(target: FitTarget): void {
      pending.delete(target);
    },
  };
}
