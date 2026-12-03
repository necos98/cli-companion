// Stato git dei file nell'albero: dai cambiamenti di `files_git_status` (percorsi relativi con
// `/`; una cartella non tracciata finisce con `/`) si ricava il badge di ogni elemento e il punto
// delle cartelle che contengono modifiche. Funzioni pure a zero dipendenze (solo i tipi dei
// bindings), importabili sia dall'app sia dai test `node --test`.

import type { FilesGitChange } from "../bindings/FilesGitChange.ts";
import type { FilesGitState } from "../bindings/FilesGitState.ts";
import type { FilesRoot } from "../bindings/FilesRoot.ts";
import { ancestorDirs } from "./fileTree.ts";

interface BadgeMeta {
  /** Sigla nel badge. */
  letter: string;
  /** Per gli screen reader e il tooltip. */
  label: string;
}

/** Una variante mancante o nuova in Rust non compila. */
export const GIT_BADGES: Record<FilesGitState, BadgeMeta> = {
  modified: { letter: "M", label: "modificato" },
  added: { letter: "A", label: "aggiunto" },
  deleted: { letter: "D", label: "rimosso" },
  renamed: { letter: "R", label: "rinominato" },
  untracked: { letter: "??", label: "non tracciato" },
  conflict: { letter: "U", label: "in conflitto" },
};

/** Dal piu' importante: il punto di una cartella prende lo stato piu' grave fra quelli che contiene. */
const PRECEDENCE: readonly FilesGitState[] = ["conflict", "modified", "deleted", "added", "renamed", "untracked"];

const rank = (state: FilesGitState): number => PRECEDENCE.indexOf(state);

export interface GitIndex {
  /** Stato dei percorsi citati dal backend (le cartelle non tracciate senza la `/` finale). */
  exact: ReadonlyMap<string, FilesGitState>;
  /** Cartelle non tracciate: tutto cio' che sta sotto e' non tracciato. */
  untrackedDirs: ReadonlySet<string>;
  /** Stato piu' grave di cio' che sta sotto ogni cartella. */
  below: ReadonlyMap<string, FilesGitState>;
}

export const EMPTY_GIT_INDEX: GitIndex = { exact: new Map(), untrackedDirs: new Set(), below: new Map() };

export function buildGitIndex(changes: readonly FilesGitChange[]): GitIndex {
  const exact = new Map<string, FilesGitState>();
  const untrackedDirs = new Set<string>();
  const below = new Map<string, FilesGitState>();
  for (const { path, state } of changes) {
    const clean = path.endsWith("/") ? path.slice(0, -1) : path;
    if (clean === "") continue;
    exact.set(clean, state);
    if (path.endsWith("/")) untrackedDirs.add(clean);
    for (const dir of ancestorDirs(clean)) {
      const seen = below.get(dir);
      if (seen === undefined || rank(state) < rank(seen)) below.set(dir, state);
    }
  }
  return { exact, untrackedDirs, below };
}

/** Stato di un elemento: il suo, oppure "non tracciato" se sta dentro una cartella non tracciata. */
export function stateOf(index: GitIndex, path: string): FilesGitState | null {
  const own = index.exact.get(path);
  if (own !== undefined) return own;
  return ancestorDirs(path).some((dir) => index.untrackedDirs.has(dir)) ? "untracked" : null;
}

/** Stato da mostrare come punto su una cartella che contiene modifiche (`conflict` prima di tutto); `null` se non ne ha. */
export function folderDot(index: GitIndex, path: string): FilesGitState | null {
  return index.below.get(path) ?? null;
}

/** Il file e' stato toccato da un agente: modificato, aggiunto o rinominato nel worktree di un task. */
export function modifiedByAgent(root: FilesRoot, state: FilesGitState | null): boolean {
  return root.kind === "task" && (state === "modified" || state === "added" || state === "renamed");
}
