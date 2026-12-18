import { useRef } from "react";
import { X } from "lucide-react";
import { ACTIVE_FILTER_LABEL } from "../lib/workspaceFilters";
import type { WorkspaceFilters } from "../lib/workspaceFilters";
import { cn } from "../lib/utils";
import WorkspaceFilterMenu from "./WorkspaceFilterMenu";
import WorkspaceSearchField from "./WorkspaceSearchField";

interface WorkspaceSearchBarProps {
  query: string;
  onQueryChange: (query: string) => void;
  filters: WorkspaceFilters;
  onFiltersChange: (filters: WorkspaceFilters) => void;
  /** Invio nel campo: apre il primo workspace mostrato. */
  onSubmit: () => void;
  className?: string;
}

/**
 * Ricerca e filtri dei workspace, in sidebar e Home: il campo, il menu dei filtri e, sotto, il filtro attivo,
 * che si toglie con un clic. Lo stato lo tiene chi la usa.
 */
export default function WorkspaceSearchBar({
  query,
  onQueryChange,
  filters,
  onFiltersChange,
  onSubmit,
  className,
}: WorkspaceSearchBarProps) {
  const menuRef = useRef<HTMLButtonElement>(null);

  const clearActive = () => {
    onFiltersChange({ ...filters, active: false });
    // L'etichetta sparisce: il fuoco passa al menu da cui il filtro si riattiva.
    menuRef.current?.focus();
  };

  return (
    <div className={cn("flex flex-col gap-1.5", className)}>
      <div className="flex items-center gap-1.5">
        <WorkspaceSearchField value={query} onChange={onQueryChange} onSubmit={onSubmit} className="min-w-0 flex-1" />
        <WorkspaceFilterMenu filters={filters} onChange={onFiltersChange} triggerRef={menuRef} />
      </div>
      {filters.active && (
        <button
          type="button"
          onClick={clearActive}
          title="Togli il filtro"
          aria-label={`Togli il filtro: ${ACTIVE_FILTER_LABEL}`}
          className="flex h-6 max-w-full items-center gap-1.5 self-start rounded-full border border-border-strong bg-surface-2 pl-2.5 pr-2 text-[11.5px] text-foreground transition-colors hover:bg-sel focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        >
          <span className="truncate">{ACTIVE_FILTER_LABEL}</span>
          <X className="h-3 w-3 flex-shrink-0" aria-hidden="true" />
        </button>
      )}
    </div>
  );
}
