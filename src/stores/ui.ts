// Stato dell'interfaccia: dialoghi (palette dei comandi compresa), richieste
// alla sezione Task, avviso della sidebar e flag di avvio. Ogni transizione ritorna lo stesso stato se non cambia nulla.

import { createStore } from "../lib/store.ts";
import type { OutdatedPlugin } from "../lib/tauri.ts";
import { DEFAULT_SETTINGS_TAB } from "../lib/settingsPages.ts";
import type { SettingsTab } from "../lib/settingsPages.ts";
import type { TasksManagerIntent } from "../lib/taskViews.ts";

export interface SettingsState {
  open: boolean;
  tab: SettingsTab;
  /** Workspace selezionato nelle pagine per-workspace. */
  workspaceId?: string;
}

export interface UiState {
  addWorkspaceOpen: boolean;
  /** Workspace di cui si sta cambiando la cartella (dialogo "Cambia cartella"); `null` = chiuso. */
  locationWorkspaceId: string | null;
  /** Workspace da cui si è scelto "Nuovo gruppo…" (dialogo del gruppo nuovo); `null` = chiuso. */
  newGroupWorkspaceId: string | null;
  /** Dialogo che propone e segue l'installazione della dettatura vocale. */
  dictationInstallOpen: boolean;
  settings: SettingsState;
  /** Palette dei comandi aperta. */
  paletteOpen: boolean;
  /** Richiesta alla sezione Task (dettaglio di un task / "Nuovo task"). */
  managerIntent: TasksManagerIntent | null;
  /** Ultimo `nonce` assegnato a una richiesta. */
  intentNonce: number;
  /** Avviso temporaneo (es. preset Task Intake non disponibile), mostrato nella sidebar. */
  notice: string | null;
  updateAvailable: boolean;
  outdatedPlugins: OutdatedPlugin[];
  /** Sessione ripristinata (o assente): l'app è pronta. */
  sessionReady: boolean;
}

export const INITIAL_UI: UiState = {
  addWorkspaceOpen: false,
  locationWorkspaceId: null,
  newGroupWorkspaceId: null,
  dictationInstallOpen: false,
  settings: { open: false, tab: DEFAULT_SETTINGS_TAB },
  paletteOpen: false,
  managerIntent: null,
  intentNonce: 0,
  notice: null,
  updateAvailable: false,
  outdatedPlugins: [],
  sessionReady: false,
};

/** Un dialogo è aperto: le scorciatoie globali non fanno nulla. */
export function modalOpen(s: UiState): boolean {
  return (
    s.settings.open ||
    s.addWorkspaceOpen ||
    s.locationWorkspaceId !== null ||
    s.newGroupWorkspaceId !== null ||
    s.dictationInstallOpen ||
    s.paletteOpen
  );
}

export function setAddWorkspaceOpen(s: UiState, open: boolean): UiState {
  return s.addWorkspaceOpen === open ? s : { ...s, addWorkspaceOpen: open };
}

/** Apre il dialogo "Cambia cartella" sul workspace `id`, o lo chiude con `null`. */
export function setLocationWorkspace(s: UiState, id: string | null): UiState {
  return s.locationWorkspaceId === id ? s : { ...s, locationWorkspaceId: id };
}

/** Apre il dialogo "Nuovo gruppo" a partire dal workspace `id`, o lo chiude con `null`. */
export function setNewGroupWorkspace(s: UiState, id: string | null): UiState {
  return s.newGroupWorkspaceId === id ? s : { ...s, newGroupWorkspaceId: id };
}

export function setDictationInstallOpen(s: UiState, open: boolean): UiState {
  return s.dictationInstallOpen === open ? s : { ...s, dictationInstallOpen: open };
}

/** Apre le Impostazioni su una pagina (e su un workspace, per quelle per-workspace). */
export function openSettings(s: UiState, tab: SettingsTab, workspaceId?: string): UiState {
  const cur = s.settings;
  if (cur.open && cur.tab === tab && cur.workspaceId === workspaceId) return s;
  return { ...s, settings: { open: true, tab, workspaceId } };
}

/** Chiude le Impostazioni; pagina e workspace restano, finché la riapertura non li imposta. */
export function closeSettings(s: UiState): UiState {
  return s.settings.open ? { ...s, settings: { ...s.settings, open: false } } : s;
}

/**
 * Richiesta alla sezione Task (dettaglio di un task, "Nuovo task"), con un nuovo `nonce`: serve a
 * riarmare l'effetto della sezione anche se è già aperta. Senza richiesta azzera quella pendente.
 */
export function requestManager(s: UiState, intent?: Omit<TasksManagerIntent, "nonce">): UiState {
  if (!intent) return s.managerIntent === null ? s : { ...s, managerIntent: null };
  const nonce = s.intentNonce + 1;
  return { ...s, managerIntent: { ...intent, nonce }, intentNonce: nonce };
}

export function setPaletteOpen(s: UiState, open: boolean): UiState {
  return s.paletteOpen === open ? s : { ...s, paletteOpen: open };
}

/** La richiesta di apertura vale una volta: il manager l'ha letta, poi si azzera. */
export function consumeIntent(s: UiState): UiState {
  return s.managerIntent === null ? s : { ...s, managerIntent: null };
}

export function setNotice(s: UiState, text: string | null): UiState {
  return s.notice === text ? s : { ...s, notice: text };
}

export function setUpdateAvailable(s: UiState, available: boolean): UiState {
  return s.updateAvailable === available ? s : { ...s, updateAvailable: available };
}

export function setOutdatedPlugins(s: UiState, list: OutdatedPlugin[]): UiState {
  return s.outdatedPlugins === list ? s : { ...s, outdatedPlugins: list };
}

export function setSessionReady(s: UiState, ready: boolean): UiState {
  return s.sessionReady === ready ? s : { ...s, sessionReady: ready };
}

export function createUiStore() {
  const store = createStore<UiState>(INITIAL_UI);
  return {
    ...store,
    setAddWorkspaceOpen: (open: boolean) => store.update((s) => setAddWorkspaceOpen(s, open)),
    setLocationWorkspace: (id: string | null) => store.update((s) => setLocationWorkspace(s, id)),
    setNewGroupWorkspace: (id: string | null) => store.update((s) => setNewGroupWorkspace(s, id)),
    setDictationInstallOpen: (open: boolean) => store.update((s) => setDictationInstallOpen(s, open)),
    openSettings: (tab: SettingsTab, workspaceId?: string) => store.update((s) => openSettings(s, tab, workspaceId)),
    closeSettings: () => store.update(closeSettings),
    requestManager: (intent?: Omit<TasksManagerIntent, "nonce">) => store.update((s) => requestManager(s, intent)),
    setPaletteOpen: (open: boolean) => store.update((s) => setPaletteOpen(s, open)),
    consumeIntent: () => store.update(consumeIntent),
    setNotice: (text: string | null) => store.update((s) => setNotice(s, text)),
    setUpdateAvailable: (available: boolean) => store.update((s) => setUpdateAvailable(s, available)),
    setOutdatedPlugins: (list: OutdatedPlugin[]) => store.update((s) => setOutdatedPlugins(s, list)),
    setSessionReady: (ready: boolean) => store.update((s) => setSessionReady(s, ready)),
  };
}

export const uiStore = createUiStore();
