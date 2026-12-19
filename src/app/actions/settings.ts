// Dialoghi e impostazioni: apertura di Impostazioni, "Aggiungi workspace", "Cambia cartella" e "Nuovo gruppo",
// e i valori che le Impostazioni riportano all'app.

import { api } from "../../lib/tauri";
import type { BotSettings, Workspace } from "../../lib/tauri";
import { report } from "../../lib/errors";
import { refreshIntegrations } from "./integrations";
import { configStore } from "../../stores/config";
import { uiStore } from "../../stores/ui";
import { workspacesStore } from "../../stores/workspaces";

/** Impostazioni: sulla pagina "Aggiornamenti" se ce n'è uno disponibile (pallino acceso). */
export function openSettings(): void {
  uiStore.openSettings(uiStore.getState().updateAvailable ? "updates" : "general");
}

/** Impostazioni sulla pagina Agenti (attivi, predefinito, installazione). */
export function openAgentSettings(): void {
  uiStore.openSettings("agents");
}

/** Impostazioni sulla pagina dei workspace (tutti, archiviati compresi). */
export function openWorkspaceListSettings(): void {
  uiStore.openSettings("workspaces");
}

/** Impostazioni sulla pagina per esportare e importare la configurazione. */
export function openTransferSettings(): void {
  uiStore.openSettings("transfer");
}

/** Impostazioni sulle sessioni del workspace (avvio predefinito e avvii personalizzati). */
export function openLaunchSettings(ws: Pick<Workspace, "id">): void {
  uiStore.openSettings("w-sessions", ws.id);
}

/** Impostazioni del workspace (prima pagina dell'ambito Workspace). */
export function openWorkspaceSettings(ws: Pick<Workspace, "id">): void {
  uiStore.openSettings("w-general", ws.id);
}

export function closeSettings(): void {
  uiStore.closeSettings();
}

export function openAddWorkspace(): void {
  uiStore.setAddWorkspaceOpen(true);
}

export function closeAddWorkspace(): void {
  uiStore.setAddWorkspaceOpen(false);
}

/** Dialogo "Cambia cartella" del workspace. */
export function openWorkspaceLocation(ws: Workspace): void {
  uiStore.setLocationWorkspace(ws.id);
}

export function closeWorkspaceLocation(): void {
  uiStore.setLocationWorkspace(null);
}

/** Dialogo "Nuovo gruppo", con quel workspace già incluso. */
export function openNewGroup(ws: Pick<Workspace, "id">): void {
  uiStore.setNewGroupWorkspace(ws.id);
}

export function closeNewGroup(): void {
  uiStore.setNewGroupWorkspace(null);
}

export function setShowUsage(showUsage: boolean): void {
  configStore.patch({ showUsage });
}

export function setGlobalLaunch(globalLaunch: string | null): void {
  configStore.patch({ globalLaunch });
}

export function setBotSettings(botSettings: BotSettings): void {
  configStore.patch({ botSettings });
}

/**
 * Rilegge workspace e avvio predefinito globale: eliminare un Bot azzera i
 * predefiniti che lo usavano, e i menu non devono mostrarne uno fantasma.
 */
export async function reloadLaunchDefaults(): Promise<void> {
  try {
    const [list, settings] = await Promise.all([api.listWorkspaces(), api.getLaunchSettings()]);
    workspacesStore.loaded(list);
    configStore.patch({ globalLaunch: settings.default_launch });
  } catch (e) {
    report("aggiornamento degli avvii predefiniti", e, { notify: true });
  }
}

export function closePluginUpdate(): void {
  uiStore.setOutdatedPlugins([]);
  // Dopo un aggiornamento non seguito da riavvio lo stato va riletto.
  refreshIntegrations().catch((e) => report("rilevamento dei pacchetti installati", e));
}
