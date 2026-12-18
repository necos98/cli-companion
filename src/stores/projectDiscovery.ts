// Ricerca dei progetti non ancora collegati: le cartelle in cui si cerca e l'esito di ciascuna, che arriva per conto
// suo (una lenta non trattiene le altre). Funzioni pure + archivio.

import { createStore } from "../lib/store.ts";
import type { FolderScan } from "../bindings/FolderScan.ts";
import type { SearchFolders } from "../bindings/SearchFolders.ts";

export interface ProjectDiscoveryState {
  /** `null` finché non sono state lette. */
  folders: SearchFolders | null;
  loadError: string | null;
  /** Numero della ricerca in corso: gli esiti di una precedente si scartano. */
  run: number;
  /** Esito per cartella; una cartella assente è ancora in lettura. */
  scans: Readonly<Record<string, FolderScan>>;
}

export const INITIAL_PROJECT_DISCOVERY: ProjectDiscoveryState = { folders: null, loadError: null, run: 0, scans: {} };

/** Nuova ricerca: gli esiti precedenti non valgono più. */
export function discoveryStarted(s: ProjectDiscoveryState): ProjectDiscoveryState {
  return { ...s, loadError: null, run: s.run + 1, scans: {} };
}

/** Cartelle lette o appena cambiate. */
export function searchFoldersLoaded(s: ProjectDiscoveryState, folders: SearchFolders): ProjectDiscoveryState {
  return { ...s, folders, loadError: null };
}

/** Lettura delle cartelle fallita: quelle già note restano. */
export function searchFoldersFailed(s: ProjectDiscoveryState, loadError: string): ProjectDiscoveryState {
  return s.loadError === loadError ? s : { ...s, loadError };
}

/** Esito di una cartella nella ricerca `run`. */
export function folderScanned(
  s: ProjectDiscoveryState,
  run: number,
  path: string,
  scan: FolderScan,
): ProjectDiscoveryState {
  return s.run === run ? { ...s, scans: { ...s.scans, [path]: scan } } : s;
}

export function createProjectDiscoveryStore() {
  const store = createStore<ProjectDiscoveryState>(INITIAL_PROJECT_DISCOVERY);
  return {
    ...store,
    /** Avvia una ricerca e ne restituisce il numero. */
    started: (): number => {
      store.update(discoveryStarted);
      return store.getState().run;
    },
    foldersLoaded: (folders: SearchFolders) => store.update((s) => searchFoldersLoaded(s, folders)),
    foldersFailed: (error: string) => store.update((s) => searchFoldersFailed(s, error)),
    scanned: (run: number, path: string, scan: FolderScan) => store.update((s) => folderScanned(s, run, path, scan)),
  };
}

export const projectDiscoveryStore = createProjectDiscoveryStore();
