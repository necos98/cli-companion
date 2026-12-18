// Operazioni della sidebar sui workspace e sui loro gruppi: l'errore o l'esito arrivano nello
// stato condiviso (`sidebarStore`), da cui la lista mostra gli errori.

import { api } from "../../lib/tauri";
import type { Workspace } from "../../lib/tauri";
import { openLaunchSettings, openNewGroup, openWorkspaceLocation } from "../../app/actions/settings";
import { dissolveWorkspaceGroup, renameWorkspaceGroup, setWorkspacesGroup } from "../../app/actions/workspaceGroups";
import { archiveWorkspace, removeWorkspace, renameWorkspace } from "../../app/actions/workspaces";
import { existingGroupName, groupKey } from "../../lib/workspaceGroups";
import { groupRowId } from "../../lib/workspaceOrder";
import { workspacesStore } from "../../stores/workspaces";
import { sidebarStore } from "./sidebarState";

/** Esegue `task` con la riga segnata come occupata; in caso di errore lo mostra, altrimenti chiama `done`. */
async function runBusy(id: string, task: () => Promise<void>, done: () => void): Promise<void> {
  sidebarStore.beginBusy(id);
  try {
    await task();
    done();
  } catch (e) {
    sidebarStore.setError(String(e));
  } finally {
    sidebarStore.endBusy();
  }
}

export function saveEdit(id: string): Promise<void> {
  return runBusy(
    id,
    () => renameWorkspace(id, sidebarStore.getState().editingName),
    () => sidebarStore.stopEdit(),
  );
}

export function confirmRemove(id: string): Promise<void> {
  return runBusy(
    id,
    () => removeWorkspace(id),
    () => sidebarStore.cancelRemove(),
  );
}

export function confirmArchive(id: string): Promise<void> {
  return runBusy(
    id,
    () => archiveWorkspace(id),
    () => sidebarStore.cancelArchive(),
  );
}

/**
 * Salva il nome scritto per il gruppo `name`. Se è di un altro gruppo (anche di soli archiviati) prima chiede se
 * unirli; la conferma è un secondo salvataggio con lo stesso nome.
 */
export async function saveGroupName(name: string): Promise<void> {
  const { editingName, mergeName } = sidebarStore.getState();
  const taken =
    groupKey(editingName) === groupKey(name) ? null : existingGroupName(workspacesStore.getState().list, editingName);
  if (taken !== null && mergeName === null) {
    sidebarStore.askMerge(taken);
    return;
  }
  await runBusy(
    groupRowId(groupKey(name)),
    () => renameWorkspaceGroup(name, editingName, mergeName !== null),
    () => sidebarStore.stopEdit(),
  );
}

export function confirmDissolve(name: string): Promise<void> {
  return runBusy(
    groupRowId(groupKey(name)),
    () => dissolveWorkspaceGroup(name),
    () => sidebarStore.cancelRemove(),
  );
}

/** Mette il workspace in un gruppo esistente, o fuori dal suo con `null`. */
export function changeGroup(id: string, group: string | null): void {
  sidebarStore.setError(null);
  setWorkspacesGroup([id], group).catch((e) => sidebarStore.setError(String(e)));
}

export function openFolder(id: string): void {
  sidebarStore.setError(null);
  api.openWorkspaceFolder(id).catch((e) => sidebarStore.setError(String(e)));
}

// Il dialog delle impostazioni si apre solo a menu chiuso, così i due layer
// Radix non si sovrappongono (altrimenti resta `pointer-events: none`).
export function manageLaunches(ws: Workspace): void {
  setTimeout(() => openLaunchSettings(ws), 0);
}

/** "Nuovo gruppo…": stesso motivo, il dialogo si apre a menu chiuso. */
export function createGroup(ws: Workspace): void {
  setTimeout(() => openNewGroup(ws), 0);
}

/** "Cambia cartella…": stesso motivo, il dialogo si apre a menu chiuso. */
export function changeLocation(ws: Workspace): void {
  setTimeout(() => openWorkspaceLocation(ws), 0);
}
