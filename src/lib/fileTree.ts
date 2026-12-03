// Albero della tab File: dalle cartelle gia' lette (caricamento pigro, una per volta) e dall'insieme
// di quelle aperte si ricava l'elenco piatto delle righe da mostrare. Funzioni pure a zero
// dipendenze (solo i tipi dei bindings), importabili sia dall'app sia dai test `node --test`.

import type { FilesEntry } from "../bindings/FilesEntry.ts";

/** Percorso (relativo, con `/`) della cartella radice della vista. */
export const ROOT_DIR = "";

/** Stato della lettura di una cartella. */
export type DirState =
  | { status: "loading" }
  | { status: "error"; message: string }
  | { status: "ready"; entries: readonly FilesEntry[]; truncated: boolean };

/** Le cartelle lette finora, per percorso relativo. */
export type LoadedDirs = ReadonlyMap<string, DirState>;

export interface EntryRow {
  kind: "entry";
  /** Percorso relativo dell'elemento, con `/`. */
  path: string;
  entry: FilesEntry;
  /** 0 per gli elementi della radice. */
  depth: number;
  /** Cartella che lo contiene; `null` per gli elementi della radice. */
  parent: string | null;
  /** Solo per le cartelle: i figli sono mostrati. */
  expanded: boolean;
}

export type NoticeKind = "loading" | "error" | "empty" | "truncated";

/** Riga di servizio sotto una cartella aperta: non si sceglie e la tastiera la salta. */
export interface NoticeRow {
  kind: "notice";
  /** Chiave stabile: il percorso della cartella a cui si riferisce. */
  key: string;
  notice: NoticeKind;
  depth: number;
}

export type TreeRow = EntryRow | NoticeRow;

export const isEntryRow = (row: TreeRow): row is EntryRow => row.kind === "entry";

export function joinRelPath(dir: string, name: string): string {
  return dir === ROOT_DIR ? name : `${dir}/${name}`;
}

/** Cartella che contiene `path`; `ROOT_DIR` per un elemento della radice. */
export function parentDir(path: string): string {
  const slash = path.lastIndexOf("/");
  return slash < 0 ? ROOT_DIR : path.slice(0, slash);
}

/** Tutte le cartelle antenate di `path`, dalla piu' vicina alla radice (la radice esclusa). */
export function ancestorDirs(path: string): string[] {
  const result: string[] = [];
  for (let dir = parentDir(path); dir !== ROOT_DIR; dir = parentDir(dir)) result.push(dir);
  return result;
}

export const isDir = (entry: FilesEntry): boolean => entry.kind === "dir";

/** Il nome corrisponde al filtro (sottostringa, senza distinguere le maiuscole)? Un filtro vuoto accetta tutto. */
export function nameMatches(name: string, query: string): boolean {
  const needle = query.trim().toLowerCase();
  return needle === "" || name.toLowerCase().includes(needle);
}

function noticeRow(dir: string, notice: NoticeKind, depth: number): NoticeRow {
  return { kind: "notice", key: `${dir}\0${notice}`, notice, depth };
}

/**
 * Righe visibili, in ordine di disegno. Le cartelle e i file restano nell'ordine del backend
 * (cartelle prima). Col filtro si guardano solo gli elementi gia' caricati: restano i file che
 * corrispondono e le cartelle che ne contengono (aperte, per mostrarli) o che corrispondono
 * loro stesse (chiuse); una cartella non ancora letta non ha nulla da mostrare. Una radice non
 * ancora letta non ha righe: il caricamento e l'errore li mostra chi la legge.
 */
export function buildRows(dirs: LoadedDirs, expanded: ReadonlySet<string>, query: string): TreeRow[] {
  const filtering = query.trim() !== "";

  // Figli di una cartella aperta: le righe, oppure un avviso finche' non sono pronti.
  const childrenOf = (dir: string, depth: number): TreeRow[] => {
    const state = dirs.get(dir);
    if (state?.status === "ready") return dirRows(dir, state.entries, state.truncated, depth);
    if (filtering) return [];
    return [noticeRow(dir, state?.status === "error" ? "error" : "loading", depth)];
  };

  const dirRows = (dir: string, entries: readonly FilesEntry[], truncated: boolean, depth: number): TreeRow[] => {
    const rows: TreeRow[] = [];
    const parent = dir === ROOT_DIR ? null : dir;
    for (const entry of entries) {
      const path = joinRelPath(dir, entry.name);
      const row: EntryRow = { kind: "entry", path, entry, depth, parent, expanded: false };
      if (!isDir(entry)) {
        if (nameMatches(entry.name, query)) rows.push(row);
        continue;
      }
      // Col filtro le cartelle si aprono da sole: e' l'unico modo di mostrare i file trovati dentro.
      const children = filtering || expanded.has(path) ? childrenOf(path, depth + 1) : [];
      if (!filtering) rows.push({ ...row, expanded: expanded.has(path) }, ...children);
      else if (children.length > 0) rows.push({ ...row, expanded: true }, ...children);
      else if (nameMatches(entry.name, query)) rows.push(row);
    }
    if (!filtering && entries.length === 0) rows.push(noticeRow(dir, "empty", depth));
    if (!filtering && truncated) rows.push(noticeRow(dir, "truncated", depth));
    return rows;
  };

  const root = dirs.get(ROOT_DIR);
  return root?.status === "ready" ? dirRows(ROOT_DIR, root.entries, root.truncated, 0) : [];
}
