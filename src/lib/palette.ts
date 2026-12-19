// Palette dei comandi: filtro e navigazione da tastiera. Le voci (con le loro azioni) le costruisce il
// componente; qui c'è solo la parte pura, testata con `node --test`.

import { matchesWords, searchWords } from "./textSearch.ts";

export type PaletteGroup = "Azioni" | "Vai a" | "Sessioni" | "Task";

/** Ordine dei gruppi nella lista. */
export const PALETTE_GROUPS: readonly PaletteGroup[] = ["Azioni", "Vai a", "Sessioni", "Task"];

export interface PaletteEntry {
  id: string;
  group: PaletteGroup;
  label: string;
  /** Testo a destra, attenuato (es. il workspace). */
  hint?: string;
  /** Parole in più su cui cercare, oltre all'etichetta e al suggerimento. */
  keywords?: string;
}

/** La voce che porta agli archiviati, dove si ripristinano: solo se ce n'è almeno uno. */
export function archivedEntries(workspaces: readonly { archived?: boolean }[]): PaletteEntry[] {
  if (!workspaces.some((ws) => ws.archived)) return [];
  return [
    {
      id: "restore-ws",
      group: "Azioni",
      label: "Ripristina un workspace archiviato",
      keywords: "archivio archiviati riattiva",
    },
  ];
}

/** Quante voci mostra al massimo la lista. */
export const PALETTE_MAX = 40;

/**
 * Voci da mostrare per il testo cercato, raggruppate nell'ordine di `PALETTE_GROUPS`. Senza testo i task
 * non compaiono (sono troppi): si cercano per numero o titolo. Ogni parola cercata deve comparire
 * nell'etichetta, nel suggerimento o nelle parole chiave (senza badare a maiuscole e accenti).
 */
export function filterPalette<T extends PaletteEntry>(entries: readonly T[], query: string): T[] {
  const words = searchWords(query);
  const matching =
    words.length === 0
      ? entries.filter((e) => e.group !== "Task")
      : entries.filter((e) => matchesWords(`${e.label} ${e.hint ?? ""} ${e.keywords ?? ""}`, words));
  const rank = (e: T) => PALETTE_GROUPS.indexOf(e.group);
  return matching
    .map((e, i) => ({ e, i }))
    .sort((a, b) => rank(a.e) - rank(b.e) || a.i - b.i)
    .map(({ e }) => e)
    .slice(0, PALETTE_MAX);
}

/** Voce selezionata dopo una freccia: gira dall'ultima alla prima e viceversa; lista vuota = 0. */
export function movePaletteIndex(index: number, delta: number, length: number): number {
  if (length <= 0) return 0;
  return (((index + delta) % length) + length) % length;
}
