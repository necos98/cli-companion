import { configStore } from "../stores/config";
import { layoutStore } from "../stores/layout";
import { allSessions, sameSidebarTerminals } from "../stores/selectors";
import type { SidebarTerminal } from "../stores/selectors";
import { runtimeStore } from "../stores/tabRuntime";
import { tabsStore } from "../stores/tabs";
import { visibleWorkspaces, workspacesStore } from "../stores/workspaces";
import { useStores } from "./useStore";

/** Gli archivi da cui dipende `computeSessions`. */
export const SESSION_STORES = [layoutStore, tabsStore, runtimeStore, workspacesStore, configStore] as const;

/** Sessioni aperte di tutti i workspace visibili, lette ora dagli archivi. */
export const computeSessions = () =>
  allSessions(
    layoutStore.getState().layout,
    tabsStore.getState(),
    runtimeStore.getState(),
    visibleWorkspaces(workspacesStore.getState()),
    configStore.getState().builtinLaunches,
  );

/** Sessioni aperte di tutti i workspace visibili (worker compresi), con il loro stato. Stesso array finché non cambia nulla di visibile. */
export function useAllSessions(): SidebarTerminal[] {
  return useStores(SESSION_STORES, computeSessions, sameSidebarTerminals);
}
