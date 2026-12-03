// Vista del pannello Task per workspace: tab attiva e larghezza (stretta o
// larga) di ogni tab, ricordate in localStorage. Funzioni pure a zero
// dipendenze, importabili sia dall'app sia dai test `node --test`: lo storage
// è iniettato.

import type { StorageLike } from "./taskPanelPrefs.ts";

/** Chiave di localStorage: `{ [workspaceId]: { tab?, widths?: { [tabId]: "narrow" | "wide" } } }`. */
export const TASK_PANEL_VIEW_STORAGE_KEY = "cli-companion.task-panel.view";

/** Id della tab Task: sempre presente, e' quella di ripiego. */
export const TASK_TAB_ID = "task";

export type PanelWidthMode = "narrow" | "wide";

/** Larghezza CSS di ogni modalita': la larga e' una frazione della finestra, cosi' la griglia resta visibile. */
export const PANEL_WIDTH_CSS: Record<PanelWidthMode, string> = {
  narrow: "300px",
  wide: "min(640px, 45vw)",
};

export interface WorkspacePanelView {
  tab?: string;
  widths?: Record<string, PanelWidthMode>;
}

export type PanelViewMap = Record<string, WorkspacePanelView>;

function isWidthMode(value: unknown): value is PanelWidthMode {
  return value === "narrow" || value === "wide";
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readWidths(raw: unknown): Record<string, PanelWidthMode> | undefined {
  if (!isRecord(raw)) return undefined;
  const entries = Object.entries(raw).filter((entry): entry is [string, PanelWidthMode] => isWidthMode(entry[1]));
  return entries.length > 0 ? Object.fromEntries(entries) : undefined;
}

function readWorkspaceView(raw: unknown): WorkspacePanelView | null {
  if (!isRecord(raw)) return null;
  const view: WorkspacePanelView = {};
  if (typeof raw.tab === "string" && raw.tab !== "") view.tab = raw.tab;
  const widths = readWidths(raw.widths);
  if (widths) view.widths = widths;
  return view.tab !== undefined || view.widths !== undefined ? view : null;
}

/** Legge la mappa; storage assente, vuoto, illeggibile o malformato = tutto di default. */
export function readPanelView(storage: StorageLike | null | undefined): PanelViewMap {
  try {
    const raw = storage?.getItem(TASK_PANEL_VIEW_STORAGE_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!isRecord(parsed)) return {};
    const entries: [string, WorkspacePanelView][] = [];
    for (const [id, value] of Object.entries(parsed)) {
      const view = readWorkspaceView(value);
      if (view) entries.push([id, view]);
    }
    return Object.fromEntries(entries);
  } catch {
    return {};
  }
}

/** Scrive la mappa; gli errori di storage sono ignorati. */
export function writePanelView(storage: StorageLike | null | undefined, map: PanelViewMap): void {
  try {
    storage?.setItem(TASK_PANEL_VIEW_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // Storage non disponibile (finestra privata, quota): la vista torna ai default al riavvio.
  }
}

/** Tab attiva di un workspace; se quella ricordata non esiste piu' (tab tolta) torna la tab Task. */
export function activeTabId(map: PanelViewMap, workspaceId: string, available: readonly string[]): string {
  const saved = map[workspaceId]?.tab;
  return saved !== undefined && available.includes(saved) ? saved : TASK_TAB_ID;
}

/** Nuova mappa con la tab attiva di `workspaceId`. */
export function withActiveTab(map: PanelViewMap, workspaceId: string, tab: string): PanelViewMap {
  return { ...map, [workspaceId]: { ...map[workspaceId], tab } };
}

/** Larghezza ricordata per (workspace, tab); senza scelta vale `fallback` (il default della tab). */
export function widthModeOf(
  map: PanelViewMap,
  workspaceId: string,
  tab: string,
  fallback: PanelWidthMode = "narrow",
): PanelWidthMode {
  return map[workspaceId]?.widths?.[tab] ?? fallback;
}

/** Nuova mappa con la larghezza di (workspace, tab). */
export function withWidthMode(map: PanelViewMap, workspaceId: string, tab: string, mode: PanelWidthMode): PanelViewMap {
  const current = map[workspaceId];
  return { ...map, [workspaceId]: { ...current, widths: { ...current?.widths, [tab]: mode } } };
}

/** La modalita' opposta, per il pulsante ↔. */
export function otherWidthMode(mode: PanelWidthMode): PanelWidthMode {
  return mode === "narrow" ? "wide" : "narrow";
}

/**
 * Indice della tab da raggiungere con una freccia (circolare) o Home/End; null se il tasto non
 * navigra le tab.
 */
export function nextTabIndex(count: number, current: number, key: string): number | null {
  if (count <= 0) return null;
  switch (key) {
    case "ArrowRight":
      return (current + 1) % count;
    case "ArrowLeft":
      return (current - 1 + count) % count;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}
