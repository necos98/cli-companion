import { useCallback, useState } from "react";
import { browserStorage } from "../../lib/browserStorage";
import {
  activeTabId,
  otherWidthMode,
  readPanelView,
  widthModeOf,
  withActiveTab,
  withWidthMode,
  writePanelView,
} from "../../lib/taskPanelView";
import type { PanelViewMap, PanelWidthMode } from "../../lib/taskPanelView";

/**
 * Tab attiva e larghezza del pannello Task di un workspace, ricordate in localStorage:
 * la tab per workspace, la larghezza per (workspace, tab).
 */
export function useTaskPanelView(
  workspaceId: string,
  tabIds: readonly string[],
  defaultWidth: (tab: string) => PanelWidthMode,
) {
  const [map, setMap] = useState<PanelViewMap>(() => readPanelView(browserStorage()));

  const update = useCallback((change: (prev: PanelViewMap) => PanelViewMap) => {
    setMap((prev) => {
      const next = change(prev);
      writePanelView(browserStorage(), next);
      return next;
    });
  }, []);

  const tab = activeTabId(map, workspaceId, tabIds);
  const width = widthModeOf(map, workspaceId, tab, defaultWidth(tab));

  const selectTab = useCallback(
    (id: string) => update((prev) => withActiveTab(prev, workspaceId, id)),
    [update, workspaceId],
  );
  const setWidth = useCallback(
    (mode: PanelWidthMode) => update((prev) => withWidthMode(prev, workspaceId, tab, mode)),
    [update, workspaceId, tab],
  );
  const toggleWidth = useCallback(() => setWidth(otherWidthMode(width)), [setWidth, width]);

  return { tab, width, selectTab, setWidth, toggleWidth };
}
