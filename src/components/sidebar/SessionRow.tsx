import { proposalSummary } from "../../lib/proposalSummary";
import { memo } from "react";
import { focusTerminal } from "../../app/actions/view";
import { useStore } from "../../hooks/useStore";
import { tabBadge } from "../../lib/automation";
import { formatDuration } from "../../lib/board";
import { statusWord } from "../../lib/status";
import { cn } from "../../lib/utils";
import type { SidebarTerminal } from "../../stores/selectors";
import { boardsStore } from "../../stores/boards";
import { projectsStore } from "../../stores/project";
import { workspacesStore } from "../../stores/workspaces";
import StatusState from "../StatusState";
import { SELECTED } from "./styles";

interface Props {
  session: SidebarTerminal;
  /** È la sessione a fuoco del workspace mostrato, con le Sessioni aperte. */
  on: boolean;
  now: number;
}

/**
 * Riga di una sessione nell'albero: il titolo e, sotto, lo stato con la sua parola ("al lavoro · 1m",
 * "aspetta te"). Il titolo è quello del tab (titolo del terminale o nome dell'avvio), mai il nome interno
 * della sessione; per un worker è il titolo del task, con il badge AUTO. La sessione a fuoco ha la barra a sinistra.
 */
function SessionRow({ session, on, now }: Props) {
  const { tone } = session;
  const badge = tabBadge({ automation: session.worker });
  const { key, workspaceId } = session;
  const board = useStore(boardsStore, (s) => s.boards[workspaceId]);
  const enabled = useStore(workspacesStore, (s) => s.list.find((w) => w.id === workspaceId)?.project_enabled);
  const project = useStore(projectsStore, (s) => (enabled ? s.views[workspaceId] : undefined));
  const { count: proposals, label: proposalLabel } = proposalSummary(key, board, project);
  // Il tempo si mostra solo mentre lavora: da fermo non dice nulla.
  const age = tone === "run" && session.openedAt !== undefined ? formatDuration(now - session.openedAt) : null;
  return (
    <button
      type="button"
      onClick={() => focusTerminal(session.key)}
      title={`${session.label}${badge ? `\n${badge.title}` : ""}\n${statusWord(tone, age, true)}${proposals > 0 ? `\n${proposalLabel}` : ""}`}
      aria-current={on ? "true" : undefined}
      className={cn(
        "relative flex w-full flex-col gap-0.5 rounded-md py-[5px] pl-[26px] pr-2.5 text-left text-[12.5px] transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
        on ? SELECTED : "text-text-secondary hover:bg-surface hover:text-foreground",
      )}
    >
      <span className="flex w-full items-center gap-1.5">
        <span className="min-w-0 flex-1 truncate">{session.label}</span>
        {proposals > 0 && (
          <span
            aria-label={proposalLabel}
            className="flex-shrink-0 rounded-full bg-primary/10 px-1.5 text-[10px] text-primary"
          >
            {proposals}
          </span>
        )}
        {badge && (
          <span title={badge.title} className="flex-shrink-0 font-mono text-[9.5px] uppercase tracking-wide text-faint">
            {badge.text}
          </span>
        )}
      </span>
      <StatusState tone={tone} elapsed={age} className="w-full font-normal" />
    </button>
  );
}

export default memo(SessionRow);
