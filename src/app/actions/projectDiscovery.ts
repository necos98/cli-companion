// Progetti non ancora collegati, proposti da "Nuovo workspace": lettura e modifica delle cartelle di ricerca e ricerca
// in ciascuna. Lo stato sta in `stores/projectDiscovery.ts`; qui l'I/O col backend.

import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../../lib/tauri";
import { errorMessage, report } from "../../lib/errors";
import { projectDiscoveryStore } from "../../stores/projectDiscovery";

/** Legge le cartelle di ricerca, senza cercare; l'errore resta nello stato. */
export async function loadSearchFolders(): Promise<void> {
  try {
    projectDiscoveryStore.foldersLoaded(await api.getSearchFolders());
  } catch (e) {
    projectDiscoveryStore.foldersFailed(errorMessage(e));
    report("lettura delle cartelle di ricerca", e);
  }
}

/** Cerca da capo in tutte le cartelle, una richiesta per cartella: ognuna mostra il suo esito appena arriva. */
export async function discoverProjects(): Promise<void> {
  const run = projectDiscoveryStore.started();
  await loadSearchFolders();
  const { run: current, folders, loadError } = projectDiscoveryStore.getState();
  if (current !== run || loadError !== null || folders === null) return;
  await Promise.all(folders.folders.map((path) => scanFolder(run, path)));
}

async function scanFolder(run: number, path: string): Promise<void> {
  try {
    projectDiscoveryStore.scanned(run, path, await api.scanSearchFolder(path));
  } catch (e) {
    projectDiscoveryStore.scanned(run, path, { projects: [], error: errorMessage(e) });
    report("ricerca dei progetti nuovi", e);
  }
}

/** Fa scegliere una cartella all'utente; `null` se annulla. */
export function pickSearchFolder(): Promise<string | null> {
  return open({ directory: true, multiple: false, title: "Cartella in cui cercare i progetti" });
}

export async function addSearchFolder(path: string): Promise<void> {
  projectDiscoveryStore.foldersLoaded(await api.addSearchFolder(path));
}

export async function removeSearchFolder(path: string): Promise<void> {
  projectDiscoveryStore.foldersLoaded(await api.removeSearchFolder(path));
}
