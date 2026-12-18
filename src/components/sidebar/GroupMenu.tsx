import { memo } from "react";
import { Ellipsis } from "lucide-react";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "../ui/dropdown-menu";
import { sidebarStore } from "./sidebarState";
import { ICON_BTN, MENU_CONTENT, MENU_ITEM } from "./styles";

/** Menu ⋯ di un gruppo (riga `rowId`): rinomina e scioglie. */
function GroupMenu({ rowId, name }: { rowId: string; name: string }) {
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <button type="button" className={ICON_BTN} title="Azioni sul gruppo" aria-label={`Azioni sul gruppo ${name}`}>
          <Ellipsis />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        className={MENU_CONTENT}
        // Come nel menu del workspace: il focus va al campo della rinomina.
        onCloseAutoFocus={(e) => e.preventDefault()}
      >
        <DropdownMenuItem onSelect={() => sidebarStore.startEdit(rowId, name)} className={MENU_ITEM}>
          Rinomina gruppo
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => sidebarStore.askRemove(rowId)} className={MENU_ITEM}>
          Sciogli gruppo
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

export default memo(GroupMenu);
