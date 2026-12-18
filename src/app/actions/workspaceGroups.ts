// Gruppi di workspace: assegna, rinomina, sciogli e sposta. Backend per primo, con un solo salvataggio per azione,
// poi l'archivio: se il salvataggio fallisce resta tutto com'era.

import { api } from "../../lib/tauri";
import { groupKey } from "../../lib/workspaceGroups";
import type { WorkspaceMove } from "../../lib/workspaceOrder";
import { navStore } from "../../stores/nav";
import { workspacesStore } from "../../stores/workspaces";

/** Mette i workspace nel gruppo (nuovo o esistente); `null` li toglie dal loro. */
export async function setWorkspacesGroup(ids: string[], group: string | null): Promise<void> {
  workspacesStore.reordered(await api.setWorkspacesGroup(ids, group));
}

/** Rinomina un gruppo, che resta aperto o chiuso com'era. `merge`: il nome è di un altro gruppo, li si unisce. */
export async function renameWorkspaceGroup(from: string, to: string, merge: boolean): Promise<void> {
  const list = await api.renameWorkspaceGroup(from, to, merge);
  // Prima dell'elenco nuovo: con quello la sidebar dimentica i gruppi che non esistono più.
  if (!merge) navStore.renameGroup(groupKey(from), groupKey(to));
  workspacesStore.reordered(list);
}

export async function dissolveWorkspaceGroup(name: string): Promise<void> {
  workspacesStore.reordered(await api.dissolveWorkspaceGroup(name));
}

/** Salva lo spostamento di un workspace o di un gruppo intero. */
export async function applyWorkspaceMove({ ids, regroup }: WorkspaceMove): Promise<void> {
  workspacesStore.reordered(
    regroup ? await api.moveWorkspace(regroup.id, regroup.group, ids) : await api.reorderWorkspaces(ids),
  );
}
