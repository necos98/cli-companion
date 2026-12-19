// Navigazione: Home, In attesa di te, Terminali, workspace e sue sezioni, terminale a fuoco, palette dei comandi e
// avviso della sidebar. Funzioni di modulo (stabili): leggono lo stato dagli archivi con `getState()`,
// nessuna copia in ref.

import type { Task } from "../../lib/board";
import { activePaneId, focusTab, selectGroup, toggleMaximize } from "../../lib/layout";
import { dashboardStore } from "../../stores/dashboard";
import { hasGroup, layoutStore, shownLayout, viewWorkspaceId } from "../../stores/layout";
import { navStore, sessionsInView } from "../../stores/nav";
import type { CodeTab, WorkspaceSection } from "../../stores/nav";
import { tabsStore } from "../../stores/tabs";
import { uiStore } from "../../stores/ui";
import { dashboardShown } from "../../stores/view";
import { workspacesStore } from "../../stores/workspaces";
import type { TasksManagerIntent } from "../../lib/taskViews";
import { groupKeyOf } from "../../lib/workspaceGroups";
import { loadBoard } from "../boards";
import { currentDashboard } from "../dashboard";

/** Durata dell'avviso temporaneo nella sidebar. */
const NOTICE_MS = 6000;

let noticeTimer: ReturnType<typeof setTimeout> | undefined;

/** Avviso temporaneo nella sidebar. */
export function showNotice(text: string): void {
  uiStore.setNotice(text);
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => uiStore.setNotice(null), NOTICE_MS);
}

/** Rende visibile un workspace nella sidebar, anche se il suo gruppo è chiuso. */
function revealWorkspace(id: string): void {
  const ws = workspacesStore.get(id);
  navStore.reveal(id, ws ? groupKeyOf(ws) : null);
}

/**
 * Un terminale messo a fuoco (o appena aperto) riporta alle sessioni del suo workspace: la sezione
 * Sessioni si apre e il focus "senza gruppo" decade.
 */
export function showTerminalsOf(owner: string | undefined): void {
  if (owner) revealWorkspace(owner);
  navStore.showWorkspace("sessions");
  layoutStore.focusWorkspace(null);
}

/**
 * Un tab messo a fuoco da sidebar, Home, In attesa di te, sezione Task o notifica: torna alle
 * sessioni del suo workspace (la chiave del tab è l'id di sessione del worker).
 */
export function focusTerminal(key: string): void {
  // Tab chiuso nel frattempo: niente da mettere a fuoco, la vista resta com'è.
  const tab = tabsStore.get(key);
  if (!tab) return;
  showTerminalsOf(tab.workspaceId);
  layoutStore.apply((l) => focusTab(l, key));
}

/**
 * Seleziona un workspace senza cambiare vista. Uno senza terminali non ha un gruppo: lo si
 * "mostra" comunque (le sue sezioni Task e Codice ci sono anche senza sessioni).
 */
export function selectWorkspace(id: string): void {
  layoutStore.focusWorkspace(hasGroup(layoutStore.getState().layout, id) ? null : id);
  layoutStore.apply((l) => selectGroup(l, id));
}

/** Apre un workspace (sulla sezione data o su quella aperta l'ultima volta) e lo rende visibile nella sidebar. */
export function openWorkspace(id: string, section?: WorkspaceSection): void {
  selectWorkspace(id);
  revealWorkspace(id);
  navStore.showWorkspace(section);
  if (section === "tasks") loadBoard(id);
}

/** Apre una sezione del workspace mostrato. */
export function openSection(section: WorkspaceSection): void {
  const id = viewWorkspaceId(layoutStore.getState());
  if (id) openWorkspace(id, section);
}

export function setCodeTab(tab: CodeTab): void {
  navStore.setCodeTab(tab);
}

export function goHome(): void {
  navStore.goHome();
}

/** "In attesa di te", con il filtro di un workspace se dato. */
export function goInbox(filter?: string | null): void {
  navStore.goInbox(filter);
}

/** La dashboard con i terminali di tutti i workspace. */
export function goTerminals(): void {
  navStore.goTerminals();
}

export function setInboxFilter(id: string | null): void {
  navStore.setInboxFilter(id);
}

/** Apre o chiude un workspace nell'albero della sidebar. */
export function toggleExpanded(id: string): void {
  navStore.toggleExpanded(id);
}

/** Apre o chiude un gruppo nella sidebar. */
export function toggleGroup(key: string): void {
  navStore.toggleGroup(key);
}

/** Apre tutti i gruppi della sidebar o, se sono già aperti, li chiude; i workspace al loro interno restano com'erano. */
export function toggleAllGroups(keys: ReadonlySet<string>): void {
  navStore.toggleAllGroups(keys);
}

/**
 * Apre la sezione Task di un workspace (lo seleziona se non è quello mostrato), con un'eventuale
 * richiesta (dettaglio di un task, "Nuovo task"). Solo stato: i terminali restano montati.
 */
export function openManager(id: string, intent?: Omit<TasksManagerIntent, "nonce">): void {
  openWorkspace(id, "tasks");
  uiStore.requestManager(intent);
}

/** Apre la sessione del worker di un task o, se il suo tab è chiuso, il task nella sezione Task. */
export function openWorker(workspaceId: string, task: Pick<Task, "id" | "session">): void {
  if (task.session && tabsStore.get(task.session)) focusTerminal(task.session);
  else openManager(workspaceId, { taskId: task.id });
}

/** Ctrl+Maiusc+B: apre la sezione Task, o torna alle Sessioni se è già aperta. */
export function toggleManager(id: string): void {
  const nav = navStore.getState();
  if (viewWorkspaceId(layoutStore.getState()) === id && nav.view === "workspace" && nav.section === "tasks") {
    navStore.showWorkspace("sessions");
    return;
  }
  openManager(id);
}

/**
 * Ctrl+Maiusc+M: massimizza/ripristina il pannello attivo della dashboard o, con le sessioni in vista, del
 * workspace mostrato. Nessun pannello attivo: niente.
 */
export function toggleMaximizeActivePane(): void {
  if (dashboardShown(navStore.getState())) {
    const { activeKey } = currentDashboard();
    if (activeKey) dashboardStore.toggleMaximized(activeKey);
    return;
  }
  if (!sessionsInView(navStore.getState())) return;
  const id = activePaneId(shownLayout(layoutStore.getState()));
  if (id) layoutStore.apply((l) => toggleMaximize(l, id));
}

/** Palette dei comandi: si apre dal campo "Cerca o esegui un comando" della barra del titolo. */
export function openPalette(): void {
  uiStore.setPaletteOpen(true);
}

export function closePalette(): void {
  uiStore.setPaletteOpen(false);
}
