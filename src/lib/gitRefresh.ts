// Pianificazione degli aggiornamenti Git (sidebar e intestazioni dei pannelli):
// quando un dato è scaduto e come evitare chiamate sovrapposte per la stessa
// chiave. Logica pura a zero dipendenze, testata con `node --test`.

/** Ogni quanto si rilegge lo stato Git (branch, scarto, modifiche) dei workspace visibili. */
export const STATUS_POLL_MS = 15_000;

/** Ogni quanto si rilegge il numero di pull request aperte (la chiamata a `gh` è più lenta). */
export const PULL_REQUESTS_POLL_MS = 120_000;

/** Oltre questa età l'utente git di un workspace si rilegge al ritorno in primo piano (cambia di rado). */
export const IDENTITIES_MAX_AGE_MS = 10 * 60_000;

/** Quanti workspace si leggono insieme per l'utente git: ognuno avvia processi, e possono essere decine. */
export const IDENTITIES_CONCURRENCY = 4;

/** Istante (ms) dell'ultima lettura, per id di workspace. */
export type RefreshTimes = Readonly<Record<string, number>>;

/** Gli id con il dato mai letto o più vecchio di `intervalMs`, nell'ordine dato. */
export function dueIds(ids: readonly string[], last: RefreshTimes, now: number, intervalMs: number): string[] {
  return ids.filter((id) => {
    const at = last[id];
    return at === undefined || now - at >= intervalMs;
  });
}

/** Ultima lettura di un dato che dipende dalla cartella del workspace. */
export interface FolderRead {
  at: number;
  folder: string;
}

export interface FolderReadPlan {
  /** Letture da ricordare: quelle ancora valide e quelle da fare adesso. */
  reads: Readonly<Record<string, FolderRead>>;
  /** Da leggere: mai letti, spostati in un'altra cartella o letti da almeno `maxAgeMs`. */
  due: string[];
  /** Il dato già letto riguarda ancora la cartella attuale (anche se è da rileggere). */
  isCurrent: (id: string) => boolean;
}

/** Cosa rileggere, dati i workspace di adesso (`folders`: id → cartella) e le ultime letture. */
export function planFolderReads(
  folders: ReadonlyMap<string, string>,
  last: Readonly<Record<string, FolderRead>>,
  now: number,
  maxAgeMs: number,
): FolderReadPlan {
  const current = new Map<string, FolderRead>();
  for (const [id, folder] of folders) if (last[id]?.folder === folder) current.set(id, last[id]);
  const readTimes = Object.fromEntries([...current].map(([id, read]) => [id, read.at]));
  const due = dueIds([...folders.keys()], readTimes, now, maxAgeMs);
  const started = due.map((id) => [id, { at: now, folder: folders.get(id) ?? "" }] as const);
  return { reads: Object.fromEntries([...current, ...started]), due, isCurrent: (id) => current.has(id) };
}

/**
 * Esegue al massimo `max` operazioni insieme; le altre aspettano il loro turno, nell'ordine di arrivo. Esito o
 * errore di ogni operazione tornano a chi l'ha chiesta.
 */
export function createConcurrencyLimit(max: number): <T>(task: () => Promise<T>) => Promise<T> {
  let running = 0;
  const waiting: (() => void)[] = [];
  return async (task) => {
    // Chi finisce cede il posto a chi aspetta: `running` non scende, e nessuno può passargli davanti.
    if (running >= max) await new Promise<void>((resolve) => waiting.push(resolve));
    else running++;
    try {
      return await task();
    } finally {
      const next = waiting.shift();
      if (next) next();
      else running--;
    }
  };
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
