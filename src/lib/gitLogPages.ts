// Storia a pagine: unione delle pagine e ricerca nel messaggio. Funzioni pure a
// zero dipendenze, testate con `node --test`.

import type { GitCommit } from "../bindings/GitCommit.ts";

/** Commit per pagina (il backend ne concede al massimo 200). */
export const LOG_PAGE_SIZE = 50;

/** Dopo una pagina piena ce ne puo' essere un'altra; una piu' corta e' l'ultima. */
export const hasMorePages = (page: readonly unknown[]): boolean => page.length >= LOG_PAGE_SIZE;

/**
 * Accoda una pagina. Un commit nuovo arrivato tra due richieste sposta lo
 * scarto e ripete il fondo della pagina precedente: i doppioni si scartano
 * (vale il primo, gia' mostrato).
 */
export function appendCommitPage(loaded: readonly GitCommit[], page: readonly GitCommit[]): GitCommit[] {
  const seen = new Set(loaded.map((c) => c.hash));
  return [...loaded, ...page.filter((c) => !seen.has(c.hash))];
}

/** Commit il cui messaggio (oggetto) contiene `query`, senza badare a maiuscole e spazi ai bordi; vuota = tutti. */
export function commitsMatching<T extends Pick<GitCommit, "subject">>(commits: readonly T[], query: string): T[] {
  const needle = query.trim().toLowerCase();
  return needle === "" ? [...commits] : commits.filter((c) => c.subject.toLowerCase().includes(needle));
}

const DATE_LOCALE = "it-IT";

/** Data e ora di un commit ("3 dic 2026, 10:28"); vuota se il valore non e' una data. */
export function formatCommitDate(ms: number): string {
  const date = new Date(ms);
  return Number.isNaN(date.getTime())
    ? ""
    : date.toLocaleString(DATE_LOCALE, { dateStyle: "medium", timeStyle: "short" });
}
