import { useRef } from "react";
import { X } from "lucide-react";
import { activeFilters } from "../lib/workspaceFilters";
import type { WorkspaceFilters } from "../lib/workspaceFilters";
import type { GitUser } from "../lib/workspaceUsers";
import { cn } from "../lib/utils";
import WorkspaceFilterMenu from "./WorkspaceFilterMenu";
import WorkspaceSearchField from "./WorkspaceSearchField";

interface WorkspaceSearchBarProps {
  query: string;
  onQueryChange: (query: string) => void;
  filters: WorkspaceFilters;
  onFiltersChange: (filters: WorkspaceFilters) => void;
  /** Gli utenti trovati nei workspace, per il menu dei filtri. */
  knownUsers: readonly GitUser[];
  /** Invio nel campo: apre il primo workspace mostrato. */
  onSubmit: () => void;
  className?: string;
}

/**
 * Ricerca e filtri dei workspace, in sidebar e Home: il campo, il menu dei filtri e, sotto, i filtri attivi,
 * che si tolgono con un clic. Lo stato lo tiene chi la usa.
 */
export default function WorkspaceSearchBar({
  query,
  onQueryChange,
  filters,
  onFiltersChange,
  knownUsers,
  onSubmit,
  className,
}: WorkspaceSearchBarProps) {
  const menuRef = useRef<HTMLButtonElement>(null);
  const active = activeFilters(filters);

  const apply = (next: WorkspaceFilters) => {
    onFiltersChange(next);
    // L'etichetta sparisce: il fuoco passa al menu da cui il filtro si riattiva.
    menuRef.current?.focus();
  };

  return (
    <div className={cn("flex flex-col gap-1.5", className)}>
      <div className="flex items-center gap-1.5">
        <WorkspaceSearchField value={query} onChange={onQueryChange} onSubmit={onSubmit} className="min-w-0 flex-1" />
        <WorkspaceFilterMenu
          filters={filters}
          onChange={onFiltersChange}
          knownUsers={knownUsers}
          triggerRef={menuRef}
        />
      </div>
      {active.length > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {active.map(({ key, label, without }) => (
            <button
              key={key}
              type="button"
              onClick={() => apply(without)}
              title="Togli il filtro"
              aria-label={`Togli il filtro: ${label}`}
              className="flex h-6 max-w-full items-center gap-1.5 rounded-full border border-border-strong bg-surface-2 pl-2.5 pr-2 text-[11.5px] text-foreground transition-colors hover:bg-sel focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
            >
              <span className="truncate">{label}</span>
              <X className="h-3 w-3 flex-shrink-0" aria-hidden="true" />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
