import { memo } from "react";
import { ChevronDown, Plus } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "../ui/dropdown-menu";
import { spawnTab } from "../../app/actions/tabs";
import { useStore } from "../../hooks/useStore";
import type { Workspace } from "../../lib/tauri";
import { configStore, defaultLaunchFor } from "../../stores/config";
import LaunchItems from "../sidebar/LaunchItems";
import { manageLaunches } from "../sidebar/actions";
import { MENU_CONTENT, MENU_ITEM } from "../sidebar/styles";

const PRIMARY =
  "flex h-7 items-center gap-1.5 bg-primary text-[12.5px] font-medium text-primary-foreground transition-colors hover:bg-white focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring";

/**
 * "Nuova sessione": pulsante diviso. A sinistra l'avvio predefinito del workspace (shell vuota se non ce
 * n'è uno), a destra il menu con agenti, avvii personalizzati e "Gestisci avvii…".
 */
function NewSessionButton({ ws }: { ws: Workspace }) {
  const def = useStore(configStore, (s) => defaultLaunchFor(s, ws));
  return (
    <div className="flex">
      <button
        type="button"
        onClick={() => spawnTab(ws)}
        title={def ? `Avvia: ${def.name}` : "Apre una shell vuota"}
        className={`${PRIMARY} rounded-l-md px-2.5`}
      >
        <Plus className="h-3.5 w-3.5" aria-hidden="true" />
        Nuova sessione
      </button>
      <DropdownMenu modal={false}>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label="Scegli cosa avviare"
            title="Scegli cosa avviare"
            className={`${PRIMARY} rounded-r-md border-l border-pane-area/40 px-1.5`}
          >
            <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          align="end"
          className={`${MENU_CONTENT} w-[260px]`}
          onCloseAutoFocus={(e) => e.preventDefault()}
        >
          <LaunchItems ws={ws} includeRoles={false} />
          <DropdownMenuSeparator className="mx-1.5 bg-border" />
          <DropdownMenuItem onSelect={() => manageLaunches(ws)} className={`${MENU_ITEM} text-faint`}>
            Gestisci avvii…
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

export default memo(NewSessionButton);
