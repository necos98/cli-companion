import type { RefObject } from "react";
import { ListFilter } from "lucide-react";
import { ACTIVE_FILTER_LABEL } from "../lib/workspaceFilters";
import type { WorkspaceFilters } from "../lib/workspaceFilters";
import { cn } from "../lib/utils";
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuLabel,
  DropdownMenuTrigger,
} from "./ui/dropdown-menu";

interface WorkspaceFilterMenuProps {
  filters: WorkspaceFilters;
  onChange: (filters: WorkspaceFilters) => void;
  triggerRef: RefObject<HTMLButtonElement>;
}

/** Pulsante "Filtra i workspace" con il suo menu: un gruppo per ogni genere di filtro. */
export default function WorkspaceFilterMenu({ filters, onChange, triggerRef }: WorkspaceFilterMenuProps) {
  const label = filters.active ? `Filtra i workspace (attivo: ${ACTIVE_FILTER_LABEL})` : "Filtra i workspace";
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <button
          ref={triggerRef}
          type="button"
          title={label}
          aria-label={label}
          className={cn(
            "grid h-7 w-7 flex-shrink-0 place-items-center rounded-[7px] border transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
            filters.active
              ? "border-primary bg-primary text-primary-foreground"
              : "bg-pane-area text-muted-foreground hover:border-border-strong hover:text-foreground",
          )}
        >
          <ListFilter className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-[230px]">
        <DropdownMenuGroup>
          <DropdownMenuLabel className="text-[11px] font-medium uppercase tracking-[0.07em] text-faint">
            Attività
          </DropdownMenuLabel>
          <DropdownMenuCheckboxItem
            checked={filters.active}
            onCheckedChange={(active) => onChange({ ...filters, active })}
            className="text-[13px]"
          >
            {ACTIVE_FILTER_LABEL}
          </DropdownMenuCheckboxItem>
        </DropdownMenuGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
