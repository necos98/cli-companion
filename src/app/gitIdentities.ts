// Aggiornamento dell'utente git dei workspace visibili (`gitIdentitiesStore`): pochi alla volta, senza chiamate
// sovrapposte per lo stesso workspace. I tempi (quando) li decide `hooks/useGitIdentitySync.ts`.

import { api } from "../lib/tauri";
import { report } from "../lib/errors";
import {
  IDENTITIES_CONCURRENCY,
  IDENTITIES_MAX_AGE_MS,
  createCoalescedRunner,
  createConcurrencyLimit,
  planFolderReads,
} from "../lib/gitRefresh";
import type { FolderRead } from "../lib/gitRefresh";
import { gitIdentitiesStore } from "../stores/gitIdentities";
import { folderKey, visibleWorkspaces, workspacesStore } from "../stores/workspaces";

/** Ultima lettura di ogni workspace. */
let reads: Readonly<Record<string, FolderRead>> = {};

/** Cartella attuale di un workspace; `undefined` se archiviato o rimosso. */
function currentFolder(id: string): string | undefined {
  const ws = visibleWorkspaces(workspacesStore.getState()).find((w) => w.id === id);
  return ws && folderKey(ws);
}

// Se durante la chiamata il workspace è stato archiviato, rimosso o collegato a un'altra cartella, il risultato
// non lo riguarda più e non si memorizza.
async function loadIdentities(id: string): Promise<void> {
  const folder = currentFolder(id);
  if (folder === undefined) return;
  try {
    const identities = await api.gitIdentities(id);
    if (currentFolder(id) === folder) gitIdentitiesStore.setIdentities(id, identities);
  } catch (e) {
    report("utente git del workspace", e);
  }
}

const limit = createConcurrencyLimit(IDENTITIES_CONCURRENCY);
const requestIdentities = createCoalescedRunner((id) => limit(() => loadIdentities(id)));

/** Rilegge subito gli utenti di un workspace (es. dopo averne collegato il repository). Archiviato o rimosso: niente. */
export function refreshIdentities(id: string): void {
  void requestIdentities(id);
}

/**
 * Legge gli utenti dei workspace visibili mai letti, spostati in un'altra cartella o letti da troppo tempo.
 * Toglie dallo store quelli non più visibili e quelli spostati: il loro utente era dell'altra cartella.
 */
export function refreshDueIdentities(now: number = Date.now()): void {
  const visible = visibleWorkspaces(workspacesStore.getState());
  const folders = new Map(visible.map((ws) => [ws.id, folderKey(ws)]));
  const plan = planFolderReads(folders, reads, now, IDENTITIES_MAX_AGE_MS);
  reads = plan.reads;
  gitIdentitiesStore.retain(plan.isCurrent);
  for (const id of plan.due) void requestIdentities(id);
}
