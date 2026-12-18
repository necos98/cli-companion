// Dashboard dei terminali: tutte le sessioni avviate dei workspace visibili in un'unica griglia. Ha un suo pannello
// attivo, un suo ingrandito e una sua vista per tab: la disposizione dei workspace (`layout.ts`) e la vista scelta lì
// (`paneView.ts`) non cambiano mai da qui. Ogni transizione ritorna lo stesso stato se non cambia nulla.

import { dashboardGrid } from "../lib/dashboardGrid.ts";
import type { Viewport } from "../lib/dashboardGrid.ts";
import type { LayoutState, PaneLayout, Rect } from "../lib/layout.ts";
import { createStore } from "../lib/store.ts";
import type { Workspace } from "../lib/tauri.ts";
import { listedIn, workspaceBlocks } from "../lib/workspaceGroups.ts";
import type { PaneView } from "./paneView.ts";
import type { TabEntry, TabsState } from "./tabs.ts";

export interface DashboardState {
  /** Riquadro che riceve la tastiera; `null` = nessuno, finché l'utente non ne sceglie uno. */
  activeKey: string | null;
  maximizedKey: string | null;
  /** Tab di cui qui si è scelta la chat: gli altri mostrano il terminale. */
  chatKeys: readonly string[];
  /** Spazio della griglia, misurato dal componente; `null` = non ancora misurato. */
  viewport: Viewport | null;
}

export const INITIAL_DASHBOARD: DashboardState = { activeKey: null, maximizedKey: null, chatKeys: [], viewport: null };

// ---------------------------------------------------------------------------
// Transizioni
// ---------------------------------------------------------------------------

export function activate(s: DashboardState, key: string): DashboardState {
  return s.activeKey === key ? s : { ...s, activeKey: key };
}

/** Ingrandisce un riquadro, che prende la tastiera, o torna alla griglia se lo è già. */
export function toggleMaximized(s: DashboardState, key: string): DashboardState {
  return { ...s, activeKey: key, maximizedKey: s.maximizedKey === key ? null : key };
}

/** Passa al riquadro dopo (`1`) o prima (`-1`), girando; con uno ingrandito si ingrandisce quello nuovo. */
export function step(s: DashboardState, keys: readonly string[], delta: 1 | -1): DashboardState {
  if (keys.length === 0) return s;
  const from = s.activeKey === null ? -1 : keys.indexOf(s.activeKey);
  const first = delta === 1 ? 0 : keys.length - 1;
  const next = keys[from < 0 ? first : (from + delta + keys.length) % keys.length];
  const maximizedKey = s.maximizedKey === null ? null : next;
  return s.activeKey === next && s.maximizedKey === maximizedKey ? s : { ...s, activeKey: next, maximizedKey };
}

export function dashboardPaneView(s: DashboardState, key: string): PaneView {
  return s.chatKeys.includes(key) ? "chat" : "terminal";
}

export function chooseView(s: DashboardState, key: string, view: PaneView): DashboardState {
  if (dashboardPaneView(s, key) === view) return s;
  return { ...s, chatKeys: view === "chat" ? [...s.chatKeys, key] : s.chatKeys.filter((k) => k !== key) };
}

/** Tab chiuso. Se aveva la tastiera non la riceve nessun altro: la dà solo l'utente. */
export function forget(s: DashboardState, key: string): DashboardState {
  if (s.activeKey !== key && s.maximizedKey !== key && !s.chatKeys.includes(key)) return s;
  return {
    ...chooseView(s, key, "terminal"),
    activeKey: s.activeKey === key ? null : s.activeKey,
    maximizedKey: s.maximizedKey === key ? null : s.maximizedKey,
  };
}

export function resize(s: DashboardState, viewport: Viewport): DashboardState {
  const same = s.viewport?.width === viewport.width && s.viewport.height === viewport.height;
  return same ? s : { ...s, viewport };
}

// ---------------------------------------------------------------------------
// Cosa mostra
// ---------------------------------------------------------------------------

/** Un terminale della dashboard e il workspace a cui appartiene. */
export interface DashboardTerminal {
  key: string;
  workspaceId: string;
}

/**
 * Le sessioni avviate, nell'ordine in cui si leggono nella sidebar: i workspace con i gruppi raccolti, e in ciascuno
 * prima le sessioni dell'utente e poi i worker. L'ordine non dipende dallo stato. Escluse le bozze di chat mai partite.
 * `workspaces` sono quelli visibili: gli archiviati non ci sono.
 */
export function dashboardTerminals(
  layout: LayoutState,
  tabs: TabsState,
  workspaces: readonly Workspace[],
): DashboardTerminal[] {
  const started = new Map(tabs.filter((t) => !t.pendingLaunch).map((t) => [t.key, t]));
  const groups = new Map(layout.groups.map((g) => [g.workspaceId, g.order]));
  return listedIn(workspaceBlocks(workspaces)).flatMap((ws) => {
    const own = (groups.get(ws.id) ?? []).map((key) => started.get(key)).filter((t): t is TabEntry => t !== undefined);
    const ordered = [...own.filter((t) => !t.automated), ...own.filter((t) => t.automated)];
    return ordered.map((t) => ({ key: t.key, workspaceId: ws.id }));
  });
}

export interface DashboardView {
  terminals: readonly DashboardTerminal[];
  panes: Readonly<Record<string, PaneLayout>>;
  /** Altezza del contenuto (px); `null` = quella dell'area. */
  height: number | null;
  activeKey: string | null;
  maximizedKey: string | null;
}

const FULL: Rect = { left: 0, top: 0, width: 100, height: 100 };

/** Disposizione della dashboard. Un riquadro attivo o ingrandito che non c'è più non conta. */
export function dashboardView(terminals: readonly DashboardTerminal[], s: DashboardState): DashboardView {
  const known = (key: string | null) => (key !== null && terminals.some((t) => t.key === key) ? key : null);
  const activeKey = known(s.activeKey);
  const maximizedKey = known(s.maximizedKey);
  const grid = dashboardGrid(terminals.length, s.viewport);
  const panes: Record<string, PaneLayout> = {};
  terminals.forEach(({ key, workspaceId }, i) => {
    const maximized = key === maximizedKey;
    const visible = maximizedKey === null || maximized;
    const rect = maximized ? FULL : visible ? grid.rects[i] : null;
    panes[key] = { rect, visible, focused: visible && key === activeKey, maximized, groupWorkspaceId: workspaceId };
  });
  return { terminals, panes, height: maximizedKey === null ? grid.height : null, activeKey, maximizedKey };
}

export function createDashboardStore() {
  const store = createStore<DashboardState>(INITIAL_DASHBOARD);
  return {
    ...store,
    activate: (key: string) => store.update((s) => activate(s, key)),
    toggleMaximized: (key: string) => store.update((s) => toggleMaximized(s, key)),
    step: (keys: readonly string[], delta: 1 | -1) => store.update((s) => step(s, keys, delta)),
    chooseView: (key: string, view: PaneView) => store.update((s) => chooseView(s, key, view)),
    forget: (key: string) => store.update((s) => forget(s, key)),
    resize: (viewport: Viewport) => store.update((s) => resize(s, viewport)),
  };
}

export const dashboardStore = createDashboardStore();
