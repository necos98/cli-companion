import { useMemo, useState } from "react";
import type { ActivitySignals } from "../lib/workspaceActivity";
import { isNarrowed, NO_FILTERS, noShownWorkspace, shownWorkspaces } from "../lib/workspaceFilters";
import { workspaceBlocks } from "../lib/workspaceGroups";
import { knownUsers } from "../lib/workspaceUsers";
import { gitIdentitiesStore, usersByWorkspace } from "../stores/gitIdentities";
import { useStore } from "./useStore";

/**
 * Testo cercato, filtri e workspace che vi corrispondono (`blocks`, raccolti nei loro gruppi), con gli utenti tra
 * cui filtrare e il messaggio da mostrare se non resta nulla. `narrowed`: c'è un testo cercato o un filtro attivo.
 * Sidebar e Home hanno ciascuna i propri, non salvati.
 */
export function useWorkspaceSearch<T extends { id: string; name: string; path: string; group?: string }>(
  workspaces: readonly T[],
  signals: ActivitySignals,
  now: number,
) {
  const [query, setQuery] = useState("");
  const [filters, setFilters] = useState(NO_FILTERS);
  const users = useStore(gitIdentitiesStore, usersByWorkspace);
  const known = useMemo(() => knownUsers(users), [users]);
  const blocks = useMemo(
    () => workspaceBlocks(workspaces, shownWorkspaces(workspaces, query, filters, { signals, users, now })),
    [workspaces, query, filters, signals, users, now],
  );
  const emptyMessage = noShownWorkspace(query, filters, known);
  return {
    query,
    setQuery,
    filters,
    setFilters,
    knownUsers: known,
    blocks,
    narrowed: isNarrowed(query, filters),
    emptyMessage,
  };
}
