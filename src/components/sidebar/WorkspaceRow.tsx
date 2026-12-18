import { memo } from "react";
import { ChevronRight, FolderSearch, Plus } from "lucide-react";
import { cn } from "../../lib/utils";
import type { Workspace } from "../../lib/tauri";
import { OPEN_IN_FILE_MANAGER, workspaceFolderPath } from "../../lib/platform";
import { workspaceActivity } from "../../lib/workspaceActivity";
import { openWorkspace, toggleExpanded } from "../../app/actions/view";
import { spawnTab } from "../../app/actions/tabs";
import { useWorkspaceInboxCount } from "../../hooks/useInbox";
import { useActivitySignal } from "../../hooks/useWorkspaceActivity";
import ActivityDot from "../ActivityDot";
import WorkspaceFavicon from "../WorkspaceFavicon";
import WorkspaceUserLabel from "../WorkspaceUserLabel";
import { ArchiveConfirm, RemoveConfirm } from "./ConfirmBars";
import RenameForm from "./RenameForm";
import SessionRow from "./SessionRow";
import WaitCount from "./WaitCount";
import WorkspaceMenu from "./WorkspaceMenu";
import { openFolder } from "./actions";
import { ICON_BTN, SELECTED } from "./styles";
import { useRowExpanded, useRowPlace, useRowSessions, useRowView } from "./useWorkspaceRow";
import { useWorkspaceReorder } from "./useWorkspaceReorder";

/** Azioni che compaiono al passaggio del mouse (e restano raggiungibili da tastiera). */
const HOVER_ACTION = "opacity-0 group-hover/line:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100";

/**
 * Un workspace nell'albero della sidebar: freccia per aprirlo o chiuderlo (anche più d'uno insieme), favicon
 * del progetto (o l'icona della cartella) e nome con sotto l'utente git (apre il workspace), pallino di
 * attività, contatore ambra di ciò che aspetta l'utente, "apri la cartella" e menu ⋯ al passaggio del mouse;
 * aperto, le sue sessioni (prima le tue, poi i worker). Legge dagli archivi solo ciò che gli serve.
 */
function WorkspaceRow({ ws, now }: { ws: Workspace; now: number }) {
  const view = useRowView(ws.id);
  const expanded = useRowExpanded(ws.id);
  const sessions = useRowSessions(ws.id);
  const place = useRowPlace(ws.id);
  const waiting = useWorkspaceInboxCount(ws.id);
  const activity = workspaceActivity(useActivitySignal(ws.id), now);
  const reorder = useWorkspaceReorder(ws.id);

  if (view.editing) return <RenameForm id={ws.id} busy={view.busy} />;

  const path = workspaceFolderPath(ws);
  return (
    <div role="group" aria-label={ws.name} {...reorder} className={cn("relative", view.dragging && "opacity-50")}>
      {view.drop && (
        <span
          aria-hidden
          className={cn(
            "pointer-events-none absolute left-1 right-1 h-0.5 rounded bg-foreground",
            view.drop === "before" ? "-top-[1px]" : "-bottom-[1px]",
          )}
        />
      )}
      <div
        className={cn(
          "group/line relative flex items-center rounded-md transition-colors",
          place !== null ? SELECTED : "hover:bg-surface",
        )}
      >
        <button
          type="button"
          onClick={() => toggleExpanded(ws.id)}
          aria-expanded={expanded}
          aria-label={`${expanded ? "Chiudi" : "Apri"} ${ws.name}`}
          className={cn(
            "grid min-h-8 w-[22px] flex-shrink-0 place-items-center self-stretch rounded-l-md hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
            place === null ? "text-faint" : "text-foreground",
          )}
        >
          <ChevronRight
            className={cn("h-3.5 w-3.5 transition-transform motion-reduce:transition-none", expanded && "rotate-90")}
          />
        </button>
        <button
          type="button"
          onClick={() => openWorkspace(ws.id)}
          title={path}
          className={cn(
            "flex min-h-8 min-w-0 flex-1 items-center gap-2 py-1 pl-0.5 pr-1 text-left text-[13px] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
            place === null && "text-text-secondary group-hover/line:text-foreground",
          )}
        >
          <WorkspaceFavicon workspaceId={ws.id} fallback="folder" />
          <span className="flex min-w-0 flex-1 flex-col">
            <span className="truncate leading-[17px]">{ws.name}</span>
            <WorkspaceUserLabel workspaceId={ws.id} className="text-[10.5px] font-normal leading-[13px] text-faint" />
          </span>
          {activity && <ActivityDot state={activity.state} label={activity.label} />}
          {waiting > 0 ? (
            <WaitCount count={waiting} />
          ) : (
            ws.kind === "wsl" && <span className="font-mono text-[10.5px] text-faint">WSL</span>
          )}
        </button>
        <button
          type="button"
          onClick={() => openFolder(ws.id)}
          title={OPEN_IN_FILE_MANAGER}
          aria-label={`${OPEN_IN_FILE_MANAGER}: ${ws.name}`}
          className={cn(ICON_BTN, HOVER_ACTION)}
        >
          <FolderSearch />
        </button>
        <span className={cn("mr-1 flex", HOVER_ACTION, "has-[[data-state=open]]:opacity-100")}>
          <WorkspaceMenu ws={ws} />
        </span>
      </div>

      {view.confirming && <RemoveConfirm id={ws.id} busy={view.busy} />}
      {view.archiving && <ArchiveConfirm id={ws.id} name={ws.name} terminals={sessions.length} busy={view.busy} />}

      {expanded && (
        <div className="mb-1.5 mt-px flex flex-col gap-px">
          <div className="flex h-6 items-center gap-1.5 pl-[26px] pr-1.5 pt-1.5 text-[10.5px] font-medium uppercase tracking-[0.07em] text-faint">
            <span>Sessioni</span>
            <button
              type="button"
              onClick={() => spawnTab(ws)}
              title="Nuova sessione"
              aria-label={`Nuova sessione in ${ws.name}`}
              className={cn(ICON_BTN, "ml-auto h-5 w-5")}
            >
              <Plus />
            </button>
          </div>
          {sessions.length === 0 ? (
            <span className="py-[5px] pl-[44px] text-[12.5px] text-faint">Nessuna sessione</span>
          ) : (
            sessions.map((s) => <SessionRow key={s.key} session={s} on={place === "sessions" && s.active} now={now} />)
          )}
        </div>
      )}
    </div>
  );
}

export default memo(WorkspaceRow);
