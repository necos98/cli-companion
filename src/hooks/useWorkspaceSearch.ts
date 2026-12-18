import { useMemo, useState } from "react";
import type { ActivitySignals } from "../lib/workspaceActivity";
import { NO_FILTERS, shownWorkspaces } from "../lib/workspaceFilters";

/** Testo cercato, filtri e workspace che vi corrispondono. Sidebar e Home hanno ciascuna i propri, non salvati. */
export function useWorkspaceSearch<T extends { id: string; name: string; path: string }>(
  workspaces: readonly T[],
  signals: ActivitySignals,
  now: number,
) {
  const [query, setQuery] = useState("");
  const [filters, setFilters] = useState(NO_FILTERS);
  const shown = useMemo(
    () => shownWorkspaces(workspaces, query, filters, signals, now),
    [workspaces, query, filters, signals, now],
  );
  return { query, setQuery, filters, setFilters, shown };
}
