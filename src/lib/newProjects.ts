// Progetti non ancora collegati in "Nuovo workspace": l'elenco unico delle cartelle di ricerca e il messaggio sul suo
// stato. Pura.

import type { FolderScan } from "../bindings/FolderScan.ts";
import type { NewProject } from "../bindings/NewProject.ts";
import type { SearchFolders } from "../bindings/SearchFolders.ts";
import { compareKeys, compareNames } from "./nameOrder.ts";

/** Ciò che serve dello stato della ricerca (`stores/projectDiscovery.ts`). */
export interface Discovery {
  folders: SearchFolders | null;
  loadError: string | null;
  scans: Readonly<Record<string, FolderScan>>;
}

/** I progetti delle cartelle già lette, in un solo ordine alfabetico; a parità di nome decide il percorso. */
export function discoveredProjects(folders: Discovery["folders"], scans: Discovery["scans"]): NewProject[] {
  return (folders?.folders ?? [])
    .flatMap((path) => scans[path]?.projects ?? [])
    .sort((a, b) => compareNames(a.name, b.name) || compareKeys(a.path, b.path));
}

/** Manca ancora l'esito di qualche cartella (o l'elenco delle cartelle). */
export function isSearching({ folders, loadError, scans }: Discovery): boolean {
  if (folders === null) return loadError === null;
  return loadError === null && folders.folders.some((path) => !scans[path]);
}

/**
 * Stato della ricerca in una riga: in corso, nulla di nuovo, quanti progetti. `total` trovati, `shown` dopo il
 * filtro. Gli errori delle singole cartelle stanno accanto a loro; vuoto se non si è potuto cercare.
 */
export function discoveryMessage(discovery: Discovery, total: number, shown: number): string {
  if (isSearching(discovery)) return "Ricerca in corso…";
  const { folders, loadError, scans } = discovery;
  if (loadError !== null || folders === null) return "";
  if (folders.folders.length === 0) return "Scegli la cartella che contiene i tuoi progetti.";
  if (total === 0) {
    const incomplete = folders.folders.some((path) => scans[path]?.error);
    return incomplete ? "Nessun progetto trovato: la ricerca non è completa." : "Nessun progetto nuovo.";
  }
  if (shown === 0) return "Nessun progetto corrisponde al filtro.";
  if (shown < total) return `${shown} di ${total} progetti`;
  return total === 1 ? "1 progetto" : `${total} progetti`;
}
