// Gestione dei workspace: aggiunta, modifica, rinomina, cambio di cartella, rimozione,
// archiviazione (ordine e gruppi in `workspaceGroups.ts`). Backend per primo, poi gli archivi.

import { api } from "../../lib/tauri";
import type { Workspace } from "../../lib/tauri";
import { report } from "../../lib/errors";
import type { ChosenLocation } from "../../lib/workspaceLocation";
import { hasGroup, layoutStore, viewWorkspaceId } from "../../stores/layout";
import { tabsStore } from "../../stores/tabs";
import { turnEndsStore } from "../../stores/turnEnds";
import { workspacesStore } from "../../stores/workspaces";
import { refreshFavicon } from "../favicons";
import { closeTab } from "./tabs";
import { openWorkspace, selectWorkspace } from "./view";

/** Un workspace appena aggiunto si apre subito, sulle sue sessioni. */
export function workspaceAdded(ws: Workspace): void {
  workspacesStore.added(ws);
  openWorkspace(ws.id, "sessions");
}

/** Apre la cartella del workspace nel file manager del sistema; un errore diventa un avviso. */
export function openWorkspaceFolder(id: string): void {
  api.openWorkspaceFolder(id).catch((e) => report("apertura della cartella del workspace", e, { notify: true }));
}

/** Apre la cartella del workspace (o un file, con `path` relativo e `/`) in VS Code; un errore diventa un avviso. */
export function openInEditor(workspaceId: string, path: string | null = null): void {
  api.openInEditor(workspaceId, path).catch((e) => report("apertura in VS Code", e, { notify: true }));
}

/** Apre un terminale di sistema nella cartella del workspace; un errore diventa un avviso. */
export function openInTerminal(workspaceId: string): void {
  api.openInTerminal(workspaceId).catch((e) => report("apertura del terminale", e, { notify: true }));
}

/**
 * Aggiorna lo stato con il Workspace restituito dal backend (rinomina,
 * modifica degli avvii): i tab già aperti lo leggono dall'elenco.
 */
export function workspaceUpdated(updated: Workspace): void {
  workspacesStore.updated(updated);
}

export async function renameWorkspace(id: string, name: string): Promise<void> {
  workspaceUpdated(await api.renameWorkspace(id, name));
}

/**
 * Collega il workspace a un'altra cartella: i tab aperti restano dove sono, i nuovi partono da lì.
 * La favicon della cartella precedente non vale più: si ricerca subito.
 */
export async function changeWorkspaceLocation(id: string, location: ChosenLocation): Promise<void> {
  workspaceUpdated(await api.setWorkspaceLocation(id, location));
  refreshFavicon(id);
}

/** Chiude i tab di un workspace, con la stessa via della chiusura da parte dell'utente. */
function closeTabsOf(workspaceId: string): void {
  for (const tab of tabsStore.getState()) {
    if (tab.workspaceId === workspaceId) closeTab(tab.key);
  }
}

export async function removeWorkspace(id: string): Promise<void> {
  await api.removeWorkspace(id);
  // Stessa via della chiusura da parte dell'utente: pty (smontaggio del
  // TerminalView), scrollback, gruppo e selezione di un altro gruppo.
  closeTabsOf(id);
  workspacesStore.removed(id);
  turnEndsStore.forget(id);
}

/** Riporta fra gli attivi un workspace archiviato, nel suo gruppo. Sidebar e Home seguono l'elenco; la pagina non cambia. */
export async function restoreWorkspace(id: string): Promise<void> {
  workspaceUpdated(await api.setWorkspaceArchived(id, false));
}

export async function archiveWorkspace(id: string): Promise<void> {
  // Prima il backend (la coda si ferma), poi la chiusura dei terminali.
  workspaceUpdated(await api.setWorkspaceArchived(id, true));
  // Si guarda se era quello mostrato PRIMA di chiudere i tab: chiuderli sposta
  // già la selezione sul gruppo vicino, mentre qui si sceglie il primo con terminali.
  const state = layoutStore.getState();
  const wasShown = viewWorkspaceId(state) === id || state.layout.activeWorkspaceId === id;
  closeTabsOf(id);
  if (!wasShown) return;
  const others = workspacesStore.getState().list.filter((w) => !w.archived && w.id !== id);
  const { layout } = layoutStore.getState();
  const next = others.find((w) => hasGroup(layout, w.id)) ?? others[0];
  layoutStore.focusWorkspace(null);
  if (next) selectWorkspace(next.id);
}
