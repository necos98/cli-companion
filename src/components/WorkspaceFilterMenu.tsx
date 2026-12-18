import type { RefObject } from "react";
import { ListFilter } from "lucide-react";
import {
  ACTIVE_FILTER_LABEL,
  NO_USER_FILTER_LABEL,
  activeFilters,
  missingUsers,
  toggleUser,
} from "../lib/workspaceFilters";
import type { WorkspaceFilters } from "../lib/workspaceFilters";
import { includesUser, userKey, userLabel } from "../lib/workspaceUsers";
import type { GitUser } from "../lib/workspaceUsers";
import { cn } from "../lib/utils";
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "./ui/dropdown-menu";

interface WorkspaceFilterMenuProps {
  filters: WorkspaceFilters;
  onChange: (filters: WorkspaceFilters) => void;
  /** Gli utenti trovati nei workspace. */
  knownUsers: readonly GitUser[];
  triggerRef: RefObject<HTMLButtonElement>;
}

type FilterChange = Pick<WorkspaceFilterMenuProps, "filters" | "onChange">;

const GROUP_LABEL = "text-[11px] font-medium uppercase tracking-[0.07em] text-faint";

/** Non chiude il menu: di utenti se ne possono scegliere più d'uno. */
const keepOpen = (e: Event): void => e.preventDefault();

/** Una voce del gruppo "Utenti": nome e, a destra, che cos'è se non è un login trovato in un workspace. */
function UserItem({ user, note, filters, onChange }: { user: GitUser; note: string | null } & FilterChange) {
  return (
    <DropdownMenuCheckboxItem
      checked={includesUser(filters.users, user)}
      onCheckedChange={() => onChange(toggleUser(filters, user))}
      onSelect={keepOpen}
      className="gap-2 text-[13px]"
    >
      <span className="min-w-0 flex-1 truncate" title={userLabel(user)}>
        {userLabel(user)}
      </span>
      {note && <span className="flex-shrink-0 text-[11px] text-faint">{note}</span>}
    </DropdownMenuCheckboxItem>
  );
}

/** Pulsante "Filtra i workspace" con il suo menu: un gruppo per ogni genere di filtro. */
export default function WorkspaceFilterMenu({ filters, onChange, knownUsers, triggerRef }: WorkspaceFilterMenuProps) {
  const active = activeFilters(filters);
  const label =
    active.length > 0 ? `Filtra i workspace (attivo: ${active.map((f) => f.label).join(", ")})` : "Filtra i workspace";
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
            active.length > 0
              ? "border-primary bg-primary text-primary-foreground"
              : "bg-pane-area text-muted-foreground hover:border-border-strong hover:text-foreground",
          )}
        >
          <ListFilter className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        className="max-h-(--radix-dropdown-menu-content-available-height) w-[250px] overflow-y-auto"
      >
        <DropdownMenuGroup>
          <DropdownMenuLabel className={GROUP_LABEL}>Attività</DropdownMenuLabel>
          <DropdownMenuCheckboxItem
            checked={filters.active}
            onCheckedChange={(checked) => onChange({ ...filters, active: checked })}
            className="text-[13px]"
          >
            {ACTIVE_FILTER_LABEL}
          </DropdownMenuCheckboxItem>
        </DropdownMenuGroup>
        <DropdownMenuSeparator />
        <DropdownMenuGroup>
          <DropdownMenuLabel className={GROUP_LABEL}>Utenti</DropdownMenuLabel>
          {knownUsers.map((user) => (
            <UserItem
              key={userKey(user)}
              user={user}
              note={user.verified ? null : "identità git"}
              filters={filters}
              onChange={onChange}
            />
          ))}
          {missingUsers(filters, knownUsers).map((user) => (
            <UserItem key={userKey(user)} user={user} note="non più presente" filters={filters} onChange={onChange} />
          ))}
          <DropdownMenuCheckboxItem
            checked={filters.noUser}
            onCheckedChange={(noUser) => onChange({ ...filters, noUser })}
            onSelect={keepOpen}
            className="text-[13px]"
          >
            {NO_USER_FILTER_LABEL}
          </DropdownMenuCheckboxItem>
        </DropdownMenuGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
