// Tastiera dell'albero (pattern WAI-ARIA "tree view"): dato il tasto e la riga attiva dice cosa
// fare. Le righe di servizio non si raggiungono. Funzioni pure, testate con `node --test`.

import { isDir, isEntryRow } from "./fileTree.ts";
import type { EntryRow, TreeRow } from "./fileTree.ts";
import { nextListIndex } from "./virtualWindow.ts";

export type TreeKeyAction =
  /** La riga attiva diventa `path`. */
  | { type: "move"; path: string }
  | { type: "expand"; path: string }
  | { type: "collapse"; path: string }
  /** Apre il file `path` in anteprima. */
  | { type: "open"; path: string };

/** Le righe raggiungibili con la tastiera, nell'ordine in cui sono disegnate. */
export const navigableRows = (rows: readonly TreeRow[]): EntryRow[] => rows.filter(isEntryRow);

/**
 * Azione per `key` con `activePath` (la riga attiva; `null` = la prima). `page` e' quante righe
 * salta PageUp/PageDown. `null` se il tasto non fa nulla (o non c'e' nessuna riga).
 */
export function treeKeyAction(
  rows: readonly TreeRow[],
  activePath: string | null,
  key: string,
  page: number,
): TreeKeyAction | null {
  const nav = navigableRows(rows);
  if (nav.length === 0) return null;
  const found = nav.findIndex((row) => row.path === activePath);
  const index = Math.max(0, found);
  const current = nav[index];
  const dir = isDir(current.entry);

  switch (key) {
    case "ArrowRight": {
      if (!dir) return null;
      if (!current.expanded) return { type: "expand", path: current.path };
      const child = nav[index + 1];
      return child?.parent === current.path ? { type: "move", path: child.path } : null;
    }
    case "ArrowLeft":
      if (dir && current.expanded) return { type: "collapse", path: current.path };
      return current.parent === null ? null : { type: "move", path: current.parent };
    case "Enter":
    case " ":
      if (!dir) return { type: "open", path: current.path };
      return { type: current.expanded ? "collapse" : "expand", path: current.path };
    default: {
      const next = nextListIndex(nav.length, index, key, page);
      return next === null ? null : { type: "move", path: nav[next].path };
    }
  }
}
