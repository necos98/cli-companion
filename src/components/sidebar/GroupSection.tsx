import { memo } from "react";
import { ChevronRight } from "lucide-react";
import { toggleGroup } from "../../app/actions/view";
import { useInboxCounts } from "../../hooks/useInbox";
import { useStore } from "../../hooks/useStore";
import { useViewWorkspaceId } from "../../hooks/useView";
import { groupActivity } from "../../lib/groupActivity";
import type { Workspace } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import type { ActivitySignals } from "../../lib/workspaceActivity";
import { GROUPS_HELD_OPEN_HINT } from "../../lib/workspaceFilters";
import { MAX_GROUP_NAME_LENGTH } from "../../lib/workspaceGroups";
import type { WorkspaceGroup } from "../../lib/workspaceGroups";
import { groupRowId } from "../../lib/workspaceOrder";
import type { DropPosition } from "../../lib/workspaceOrder";
import { navStore } from "../../stores/nav";
import ActivityDot from "../ActivityDot";
import GroupFavicon from "../GroupFavicon";
import { DissolveConfirm } from "./ConfirmBars";
import DropLine from "./DropLine";
import GroupMenu from "./GroupMenu";
import RenameForm from "./RenameForm";
import WaitCount from "./WaitCount";
import WorkspaceRow from "./WorkspaceRow";
import { saveGroupName } from "./actions";
import { sidebarStore } from "./sidebarState";
import { HOVER_ACTION, SELECTED } from "./styles";
import { useGroupReorder } from "./useWorkspaceReorder";
import { useRowView } from "./useWorkspaceRow";

interface GroupSectionProps {
  group: WorkspaceGroup<Workspace>;
  signals: ActivitySignals;
  now: number;
  /** Con ricerca o filtri i risultati si vedono anche nei gruppi chiusi, che restano salvati come chiusi. */
  forceOpen: boolean;
}

interface GroupHeaderProps extends GroupSectionProps {
  rowId: string;
  open: boolean;
  drop: DropPosition | null;
  /** Gestori del trascinamento dell'intestazione. */
  reorder: ReturnType<typeof useGroupReorder>["header"];
}

/** Intestazione di un gruppo: apre e chiude, icona, pallino e menu; da chiuso anche quanti workspace e quante attese. */
function GroupHeader({ group, signals, now, forceOpen, rowId, open, drop, reorder }: GroupHeaderProps) {
  const { byWorkspace } = useInboxCounts();
  const inWorkspace = useStore(navStore, (s) => s.view === "workspace");
  const shownId = useViewWorkspaceId();
  const activity = groupActivity(group.members, signals, now);
  const count = group.members.length;
  const waiting = group.members.reduce((sum, ws) => sum + (byWorkspace[ws.id] ?? 0), 0);
  // Chiuso, il gruppo è l'unica riga che può dire dove si trova l'utente.
  const here = !open && inWorkspace && group.members.some((ws) => ws.id === shownId);

  return (
    <div
      {...reorder}
      className={cn(
        "group/line relative flex items-center rounded-md transition-colors",
        here ? SELECTED : "hover:bg-surface",
        drop === "inside" && "ring-1 ring-inset ring-foreground",
      )}
    >
      <button
        type="button"
        onClick={() => !forceOpen && toggleGroup(group.key)}
        aria-expanded={open}
        aria-disabled={forceOpen}
        title={forceOpen ? GROUPS_HELD_OPEN_HINT : group.name}
        className={cn(
          "flex min-h-8 min-w-0 flex-1 items-center gap-1 rounded-md pr-1 text-left text-[13px] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
          !here && "font-medium text-text-secondary hover:text-foreground",
        )}
      >
        <span className="grid w-[22px] flex-shrink-0 place-items-center text-faint">
          <ChevronRight
            aria-hidden="true"
            className={cn("h-3.5 w-3.5 transition-transform motion-reduce:transition-none", open && "rotate-90")}
          />
        </span>
        <span className="-ml-0.5 flex min-w-0 flex-1 items-center gap-2">
          <GroupFavicon group={group} />
          <span className="min-w-0 truncate">{group.name}</span>
        </span>
        {activity && <ActivityDot state={activity.state} label={activity.label} className="mx-1" />}
        {!open && (
          <>
            <span title={`${count} workspace`} className="font-mono text-[10.5px] font-normal text-faint">
              {count}
              <span className="sr-only"> workspace</span>
            </span>
            <WaitCount count={waiting} className="ml-1" />
          </>
        )}
      </button>
      <span className={cn("mr-1 flex", HOVER_ACTION, "focus-within:opacity-100 has-[[data-state=open]]:opacity-100")}>
        <GroupMenu rowId={rowId} name={group.name} />
      </span>
    </div>
  );
}

/** Un gruppo nell'albero della sidebar: l'intestazione (o la sua rinomina) e, se aperto, i suoi workspace. */
function GroupSection(props: GroupSectionProps) {
  const { group, now, forceOpen } = props;
  const rowId = groupRowId(group.key);
  const view = useRowView(rowId);
  const reorder = useGroupReorder(rowId);
  const closed = useStore(navStore, (s) => s.closedGroups.includes(group.key));
  const mergeName = useStore(sidebarStore, (s) => s.mergeName);
  const open = forceOpen || !closed;

  return (
    <div
      role="group"
      aria-label={`Gruppo ${group.name}`}
      {...reorder.container}
      className={cn("relative flex flex-col gap-px", view.dragging && "opacity-50")}
    >
      <DropLine drop={view.drop} />
      {view.editing ? (
        <RenameForm
          label="Nome gruppo"
          busy={view.busy}
          maxLength={MAX_GROUP_NAME_LENGTH}
          question={mergeName === null ? undefined : `Esiste già il gruppo ${mergeName}. Unire i due gruppi?`}
          saveLabel={mergeName === null ? undefined : "Unisci"}
          onSave={() => void saveGroupName(group.name)}
        />
      ) : (
        <GroupHeader {...props} rowId={rowId} open={open} drop={view.drop} reorder={reorder.header} />
      )}
      {view.confirming && <DissolveConfirm name={group.name} busy={view.busy} />}
      {open && (
        <div className="ml-[10px] flex flex-col gap-px border-l pl-1">
          {group.shown.map((ws) => (
            <WorkspaceRow key={ws.id} ws={ws} now={now} grouped />
          ))}
        </div>
      )}
    </div>
  );
}

export default memo(GroupSection);
