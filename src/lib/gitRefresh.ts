// Pianificazione degli aggiornamenti Git (sidebar e intestazioni dei pannelli):
// quando un dato è scaduto e come evitare chiamate sovrapposte per la stessa
// chiave. Logica pura a zero dipendenze, testata con `node --test`.

/** Ogni quanto si rilegge lo stato Git (branch, scarto, modifiche) dei workspace visibili. */
export const STATUS_POLL_MS = 15_000;

/** Ogni quanto si rilegge il numero di pull request aperte (la chiamata a `gh` è più lenta). */
export const PULL_REQUESTS_POLL_MS = 120_000;

/** Istante (ms) dell'ultima lettura, per id di workspace. */
export type RefreshTimes = Readonly<Record<string, number>>;

/** Gli id con il dato mai letto o più vecchio di `intervalMs`, nell'ordine dato. */
export function dueIds(ids: readonly string[], last: RefreshTimes, now: number, intervalMs: number): string[] {
  return ids.filter((id) => {
    const at = last[id];
    return at === undefined || now - at >= intervalMs;
  });
}

/**
 * Esegue `task(key)` senza mai sovrapporre due esecuzioni della stessa chiave.
 * Una richiesta arrivata mentre la chiave è in corso non si perde (il dato
 * letto a metà potrebbe già essere vecchio, per esempio dopo un merge): ne
 * parte una sola in più al termine, qualunque sia il numero di richieste. Il
 * `task` deve gestire da sé i propri errori.
 */
export function createCoalescedRunner(task: (key: string) => Promise<void>): (key: string) => Promise<void> {
  const running = new Set<string>();
  const again = new Set<string>();
  return async (key) => {
    if (running.has(key)) {
      again.add(key);
      return;
    }
    running.add(key);
    try {
      do {
        again.delete(key);
        await task(key);
      } while (again.has(key));
    } finally {
      running.delete(key);
      again.delete(key);
    }
  };
}
