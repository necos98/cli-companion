import type { Workspace } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import { groupKeyOf, groupsIn, workspaceBlocks } from "../../lib/workspaceGroups";
import { useStore } from "../../hooks/useStore";
import { visibleWorkspaces, workspacesStore } from "../../stores/workspaces";
import {
  DropdownMenuItem,
  DropdownMenuPortal,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
} from "../ui/dropdown-menu";
import { changeGroup, createGroup } from "./actions";
import { MENU_CONTENT, MENU_ITEM } from "./styles";

/** Valore di "Nessun gruppo": la chiave di un gruppo non è mai vuota. */
const NO_GROUP = "";

const CHOICE = cn(MENU_ITEM, "pl-8");

/** Voce "Gruppo" del menu ⋯ di un workspace: un gruppo esistente, nessuno o uno nuovo. */
export default function GroupSubmenu({ ws }: { ws: Workspace }) {
  const workspaces = useStore(workspacesStore, visibleWorkspaces);
  const groups = groupsIn(workspaceBlocks(workspaces));
  const current = groupKeyOf(ws) ?? NO_GROUP;

  const choose = (key: string) => {
    if (key !== current) changeGroup(ws.id, groups.find((group) => group.key === key)?.name ?? null);
  };

  return (
    <DropdownMenuSub>
      <DropdownMenuSubTrigger className={cn(MENU_ITEM, "data-[state=open]:bg-surface-2")}>
        Gruppo
      </DropdownMenuSubTrigger>
      <DropdownMenuPortal>
        <DropdownMenuSubContent
          className={cn(
            MENU_CONTENT,
            "max-h-(--radix-dropdown-menu-content-available-height) overflow-y-auto overflow-x-hidden",
          )}
        >
          <DropdownMenuRadioGroup value={current} onValueChange={choose}>
            {groups.map((group) => (
              <DropdownMenuRadioItem key={group.key} value={group.key} title={group.name} className={CHOICE}>
                <span className="truncate">{group.name}</span>
              </DropdownMenuRadioItem>
            ))}
            <DropdownMenuRadioItem value={NO_GROUP} className={CHOICE}>
              Nessun gruppo
            </DropdownMenuRadioItem>
          </DropdownMenuRadioGroup>
          <DropdownMenuSeparator className="mx-1.5 bg-border" />
          <DropdownMenuItem onSelect={() => createGroup(ws)} className={CHOICE}>
            Nuovo gruppo…
          </DropdownMenuItem>
        </DropdownMenuSubContent>
      </DropdownMenuPortal>
    </DropdownMenuSub>
  );
}
