// La dashboard dei terminali com'è ora, letta dagli archivi. Il calcolo dipende da pochi archivi e non dallo stato
// delle sessioni: è condiviso fra tutti i pannelli e rifatto solo quando uno di quelli cambia.

import { shallowEqual } from "../lib/store";
import { dashboardStore, dashboardTerminals, dashboardView } from "../stores/dashboard";
import type { DashboardTerminal, DashboardView } from "../stores/dashboard";
import { layoutStore } from "../stores/layout";
import { tabsStore } from "../stores/tabs";
import { visibleWorkspaces, workspacesStore } from "../stores/workspaces";

const LIST_STORES = [layoutStore, tabsStore, workspacesStore] as const;

/** Gli archivi da cui dipende `currentDashboard`. */
export const DASHBOARD_STORES = [...LIST_STORES, dashboardStore] as const;

/** L'ultimo risultato di `compute`, finché gli archivi `stores` sono gli stessi. */
function memoized<T>(stores: readonly { getState: () => unknown }[], compute: () => T): () => T {
  let cache: { deps: unknown[]; value: T } | null = null;
  return () => {
    const deps = stores.map((s) => s.getState());
    if (cache === null || !shallowEqual(cache.deps, deps)) cache = { deps, value: compute() };
    return cache.value;
  };
}

/** Terminali della dashboard, nell'ordine in cui si vedono. */
export const currentTerminals: () => DashboardTerminal[] = memoized(LIST_STORES, () =>
  dashboardTerminals(
    layoutStore.getState().layout,
    tabsStore.getState(),
    visibleWorkspaces(workspacesStore.getState()),
  ),
);

export const currentDashboard: () => DashboardView = memoized(DASHBOARD_STORES, () =>
  dashboardView(currentTerminals(), dashboardStore.getState()),
);
