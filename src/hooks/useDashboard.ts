import { useCallback } from "react";
import { DASHBOARD_STORES, currentDashboard, currentTerminals } from "../app/dashboard";
import type { PaneLayout } from "../lib/layout";
import type { DashboardView } from "../stores/dashboard";
import { layoutStore, samePaneLayout, shownPaneLayouts } from "../stores/layout";
import { navStore } from "../stores/nav";
import { dashboardShown } from "../stores/view";
import { useStore, useStores } from "./useStore";

const PANE_STORES = [...DASHBOARD_STORES, navStore] as const;

/** La dashboard dei terminali è aperta. */
export function useDashboardShown(): boolean {
  return useStore(navStore, dashboardShown);
}

export function useDashboardView(): DashboardView {
  return useStores(DASHBOARD_STORES, currentDashboard);
}

const countTerminals = () => currentTerminals().length;

/** Quante sessioni avviate mostra la dashboard. */
export function useTerminalCount(): number {
  return useStores(DASHBOARD_STORES, countTerminals);
}

/** Posizione di un pannello nella vista aperta (dashboard o workspace mostrato): cambia solo se cambia la sua. */
export function useShownPane(tabId: string): PaneLayout | undefined {
  const compute = useCallback(
    () =>
      dashboardShown(navStore.getState())
        ? currentDashboard().panes[tabId]
        : shownPaneLayouts(layoutStore.getState())[tabId],
    [tabId],
  );
  return useStores(PANE_STORES, compute, samePaneLayout);
}
