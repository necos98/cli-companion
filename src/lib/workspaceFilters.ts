// Filtri dell'elenco dei workspace (menu accanto alla ricerca, in sidebar e Home), da combinare con il testo
// cercato. Puri. Un filtro nuovo è un campo di `WorkspaceFilters` e una condizione in `shownWorkspaces`.

import { activityState, NO_ACTIVITY } from "./workspaceActivity.ts";
import type { ActivitySignals } from "./workspaceActivity.ts";
import { filterWorkspaces, noWorkspaceMatch } from "./workspaceSearch.ts";

export interface WorkspaceFilters {
  /** Solo i workspace con un pallino di attività, qualunque sia. */
  active: boolean;
}

export const NO_FILTERS: WorkspaceFilters = { active: false };

/** Nome del filtro per attività, nel menu e nell'etichetta che lo toglie. */
export const ACTIVE_FILTER_LABEL = "Al lavoro o finiti da poco";

/**
 * Workspace che passano ricerca e filtri, nell'ordine scelto dall'utente. Senza testo né filtri: lo stesso
 * elenco (stesso riferimento).
 */
export function shownWorkspaces<T extends { id: string; name: string; path: string }>(
  workspaces: readonly T[],
  query: string,
  filters: WorkspaceFilters,
  signals: ActivitySignals,
  now: number,
): readonly T[] {
  const found = filterWorkspaces(workspaces, query);
  if (!filters.active) return found;
  return found.filter((ws) => activityState(signals[ws.id] ?? NO_ACTIVITY, now) !== null);
}

/** Messaggio dell'elenco quando ricerca e filtri non lasciano nulla. */
export function noShownWorkspace(query: string, filters: WorkspaceFilters): string {
  if (!filters.active) return noWorkspaceMatch(query);
  const text = query.trim();
  return `Nessun workspace al lavoro o finito da poco${text ? ` per “${text}”` : ""}.`;
}
