// Ordine dei workspace nelle impostazioni (tendina e pagina App › Workspace): alfabetico, con gruppi e workspace
// mescolati e gli archiviati in coda. È solo di visualizzazione: sidebar e Home seguono l'ordine dell'utente. Pura.

import { workspaceBlocks } from "./workspaceGroups.ts";
import type { Groupable, WorkspaceBlock } from "./workspaceGroups.ts";

/** Ciò che serve di un workspace per metterlo in ordine. */
export interface SortableWorkspace extends Groupable {
  name: string;
  archived?: boolean;
}

export interface SettingsWorkspaces<T> {
  /** Gruppi e workspace senza gruppo, in un'unica sequenza; un gruppo di soli archiviati non c'è. */
  active: WorkspaceBlock<T>[];
  /** Tutti gli archiviati, anche quelli che hanno un gruppo. */
  archived: T[];
}

/** Ordine italiano, senza badare a maiuscole e accenti e con i numeri in ordine naturale ("sito 2" < "sito 10"). */
const names = new Intl.Collator("it", { sensitivity: "base", numeric: true });

const compareKeys = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);

/** A parità di nome decide l'id: l'ordine scelto in sidebar non deve contare. */
const compareWorkspaces = (a: SortableWorkspace, b: SortableWorkspace): number =>
  names.compare(a.name, b.name) || compareKeys(a.id, b.id);

/** A parità di nome un gruppo precede un workspace. */
function compareBlocks<T extends SortableWorkspace>(a: WorkspaceBlock<T>, b: WorkspaceBlock<T>): number {
  if (a.kind === "group") {
    return b.kind === "group"
      ? names.compare(a.name, b.name) || compareKeys(a.key, b.key)
      : names.compare(a.name, b.ws.name) || -1;
  }
  return b.kind === "group" ? names.compare(a.ws.name, b.name) || 1 : compareWorkspaces(a.ws, b.ws);
}

/** I workspace come li elencano le impostazioni. L'elenco di partenza non cambia. */
export function settingsWorkspaces<T extends SortableWorkspace>(workspaces: readonly T[]): SettingsWorkspaces<T> {
  const sorted = [...workspaces].sort(compareWorkspaces);
  return {
    active: workspaceBlocks(sorted.filter((ws) => !ws.archived)).sort(compareBlocks),
    archived: sorted.filter((ws) => ws.archived),
  };
}
