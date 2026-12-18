import { memo } from "react";
import type { ReactNode } from "react";
import { GitBranch, Settings, User } from "lucide-react";
import { openSection } from "../../app/actions/view";
import { openWorkspaceSettings } from "../../app/actions/settings";
import { useWorkspaceInboxCount } from "../../hooks/useInbox";
import { useStore } from "../../hooks/useStore";
import { branchLabelOf } from "../../lib/gitInfo";
import type { Workspace } from "../../lib/tauri";
import { cn } from "../../lib/utils";
import WorkspaceFavicon from "../WorkspaceFavicon";
import WorkspaceUserLabel from "../WorkspaceUserLabel";
import { boardsStore, taskCountsOf } from "../../stores/boards";
import { gitStatusOf, gitStore } from "../../stores/git";
import { gitIdentitiesStore, usersOf } from "../../stores/gitIdentities";
import { navStore } from "../../stores/nav";
import type { WorkspaceSection } from "../../stores/nav";
import { useRowSessions } from "../sidebar/useWorkspaceRow";
import NewSessionButton from "./NewSessionButton";
import OpenInButton from "./OpenInButton";

const CHIP =
  "inline-flex h-[22px] items-center gap-[5px] whitespace-nowrap rounded-[5px] border px-[7px] font-mono text-[11.5px] text-text-secondary";

function SectionTab({
  section,
  current,
  children,
}: {
  section: WorkspaceSection;
  current: WorkspaceSection;
  children: ReactNode;
}) {
  const on = section === current;
  return (
    <button
      type="button"
      onClick={() => openSection(section)}
      aria-current={on ? "page" : undefined}
      className={cn(
        "relative flex items-center gap-[7px] px-3 text-[13px] transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
        on
          ? "font-semibold text-foreground after:absolute after:inset-x-2.5 after:-bottom-px after:h-[3px] after:rounded-t-sm after:bg-foreground"
          : "text-faint hover:text-foreground",
      )}
    >
      {children}
    </button>
  );
}

const Count = ({ children, wait = false }: { children: ReactNode; wait?: boolean }) => (
  <span className={cn("font-mono text-[11px]", wait ? "text-status-attention" : "text-faint")}>{children}</span>
);

/**
 * Intestazione del workspace: favicon del progetto (o le sue iniziali) e nome, branch del checkout principale (con i
 * commit da spingere), utente git e WSL se serve; le sezioni Sessioni · Task · Codice con i loro
 * contatori; a destra "Nuova sessione", "Apri in" e le impostazioni del workspace.
 */
function WorkspaceHeader({ ws }: { ws: Workspace }) {
  const section = useStore(navStore, (s) => s.section);
  const sessions = useRowSessions(ws.id).length;
  const waiting = useWorkspaceInboxCount(ws.id);
  const running = useStore(boardsStore, (s) => taskCountsOf(s.boards)[ws.id]?.running ?? 0);
  const git = useStore(gitStore, (s) => gitStatusOf(s, ws.id));
  const hasUser = useStore(gitIdentitiesStore, (s) => usersOf(s, ws.id).length > 0);
  const branch = branchLabelOf(git);
  const ahead = git?.upstream ? git.ahead : 0;
  const changed = git?.is_repo ? git.changed : 0;

  return (
    <header className="flex min-h-[52px] flex-shrink-0 flex-wrap items-center gap-x-4 gap-y-2 border-b px-4">
      <div className="flex min-w-0 items-center gap-2.5">
        <WorkspaceFavicon workspaceId={ws.id} name={ws.name} />
        <h1 className="m-0 truncate text-[15px] font-semibold tracking-tight">{ws.name}</h1>
        {branch && (
          <span className={CHIP} title={branch.title}>
            <GitBranch className="h-3.5 w-3.5" aria-hidden="true" />
            {branch.name}
            {ahead > 0 && <span title={`${ahead} commit da spingere`}>↑{ahead}</span>}
          </span>
        )}
        {hasUser && (
          <span className={cn(CHIP, "max-w-[200px]")}>
            <User className="h-3.5 w-3.5 flex-shrink-0" aria-hidden="true" />
            <WorkspaceUserLabel workspaceId={ws.id} />
          </span>
        )}
        {ws.kind === "wsl" && <span className={CHIP}>WSL{ws.distro ? ` · ${ws.distro}` : ""}</span>}
      </div>

      <nav aria-label="Sezioni del workspace" className="ml-2 flex gap-0.5 self-stretch">
        <SectionTab section="sessions" current={section}>
          Sessioni <Count>{sessions}</Count>
        </SectionTab>
        <SectionTab section="tasks" current={section}>
          Task
          {waiting > 0 ? <Count wait>● {waiting}</Count> : running > 0 && <Count>{running} in corso</Count>}
        </SectionTab>
        <SectionTab section="code" current={section}>
          Codice {changed > 0 && <Count>{changed === 1 ? "1 modifica" : `${changed} modifiche`}</Count>}
        </SectionTab>
      </nav>

      <div className="ml-auto flex items-center gap-1.5">
        <NewSessionButton ws={ws} />
        <OpenInButton ws={ws} />
        <button
          type="button"
          onClick={() => openWorkspaceSettings(ws)}
          title="Impostazioni del workspace"
          aria-label="Impostazioni del workspace"
          className="grid h-7 w-7 place-items-center rounded-md text-text-secondary transition-colors hover:bg-surface hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
        >
          <Settings className="h-4 w-4" />
        </button>
      </div>
    </header>
  );
}

export default memo(WorkspaceHeader);
