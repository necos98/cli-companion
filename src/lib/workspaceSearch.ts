// Ricerca dei workspace per nome, cartella, utente o gruppo (barra di ricerca della sidebar e della Home). Pura.

import { matchesWords, searchWords } from "./textSearch.ts";

/** Ultimo segmento del percorso (`C:\Projects\lampo\` → `lampo`, `/home/u/app` → `app`). */
export function folderName(path: string): string {
  const segments = path.split(/[\\/]+/).filter(Boolean);
  return segments[segments.length - 1] ?? "";
}

/**
 * Workspace che corrispondono al testo cercato, nell'ordine scelto dall'utente. Si cerca nel nome e nel nome
 * della cartella, non nel percorso intero: altrimenti una parola come "projects" corrisponderebbe a tutti.
 * `extraText` aggiunge altro testo in cui cercare (utente git, gruppo). Testo vuoto: lo stesso elenco (stesso riferimento).
 */
export function filterWorkspaces<T extends { name: string; path: string }>(
  workspaces: readonly T[],
  query: string,
  extraText: (ws: T) => string = () => "",
): readonly T[] {
  const words = searchWords(query);
  if (words.length === 0) return workspaces;
  return workspaces.filter((ws) => matchesWords(`${ws.name} ${folderName(ws.path)} ${extraText(ws)}`, words));
}
