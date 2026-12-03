import { memo } from "react";
import { ExternalLink, GitBranch as BranchIcon, Terminal } from "lucide-react";
import type { AgentBot } from "../../bindings/AgentBot";
import type { GitBranch } from "../../bindings/GitBranch";
import { canOpenTerminal, displayStatus, prUrl, statusDotClass, statusLabel } from "../../lib/board";
import type { Task } from "../../lib/board";
import { aheadBehindLabel } from "../../lib/gitBranches";
import { openablePrUrl, pullRequestLabel } from "../../lib/gitPullRequests";
import { openExternal } from "../../lib/openExternal";
import { botById, botName } from "../../lib/taskBot";
import { cn } from "@/lib/utils";
import BotAvatar from "../BotAvatar";

const BOT_AVATAR_SIZE = 14;
const ACTION =
  "inline-flex h-6 flex-shrink-0 items-center gap-1 rounded px-1.5 text-[10.5px] text-text-secondary transition-colors hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring";

interface BranchRowProps {
  branch: GitBranch;
  /** Il task del branch `task/*`, se esiste ancora nella coda. */
  task: Task | undefined;
  bots: readonly AgentBot[];
  /** Mostra i commit di questo branch. */
  onShowCommits: (branchName: string) => void;
  onFocusTab: (tabId: string) => void;
}

/** Pallino dello stato del task (come nel resto del pannello); un branch senza task ha l'icona del branch. */
function Marker({ task }: { task: Task | undefined }) {
  if (!task) return <BranchIcon className="h-3 w-3 flex-shrink-0 text-faint" aria-hidden="true" />;
  const status = displayStatus(task);
  return (
    <>
      <span
        aria-hidden="true"
        className={cn(
          "h-2 w-2 flex-shrink-0 rounded-full",
          statusDotClass(status),
          status === "running" && "animate-pulse motion-reduce:animate-none",
        )}
      />
      <span className="sr-only">Task {statusLabel(status)}: </span>
    </>
  );
}

/** Branch del task: bot, e i collegamenti al suo terminale (se e' in corso) e alla sua pull request. */
function TaskActions({ task, bots, onFocusTab }: Pick<BranchRowProps, "task" | "bots" | "onFocusTab">) {
  if (!task) return null;
  const bot = botName(bots, task.bot);
  const pr = prUrl(task);
  const safePr = pr === null ? null : openablePrUrl(pr);
  const session = canOpenTerminal(task) ? task.session : null;
  return (
    <>
      {bot && (
        <span title={`Bot: ${bot}`} className="flex flex-shrink-0 items-center">
          <BotAvatar name={bot} size={BOT_AVATAR_SIZE} image={botById(bots, task.bot)?.image ?? undefined} />
        </span>
      )}
      {session && (
        <button
          type="button"
          onClick={() => onFocusTab(session)}
          title="Vai al terminale del task"
          aria-label={`Vai al terminale del task ${task.title}`}
          className={ACTION}
        >
          <Terminal className="h-3 w-3" aria-hidden="true" />
        </button>
      )}
      {safePr && (
        <button
          type="button"
          onClick={() => openExternal(safePr)}
          title="Apri la pull request su GitHub"
          className={cn(ACTION, "text-primary")}
        >
          {pullRequestLabel(safePr)}
          <ExternalLink className="h-2.5 w-2.5" aria-hidden="true" />
        </button>
      )}
    </>
  );
}

/** Una riga della sotto-vista Branch: il nome apre la storia filtrata su quel branch. */
function BranchRow({ branch, task, bots, onShowCommits, onFocusTab }: BranchRowProps) {
  const drift = aheadBehindLabel(branch);
  return (
    <li className="flex min-w-0 items-center rounded-md hover:bg-surface-2">
      <button
        type="button"
        onClick={() => onShowCommits(branch.name)}
        title={`Mostra i commit di ${branch.name}`}
        className="flex min-w-0 flex-1 items-center gap-2 rounded-md px-1.5 py-1.5 text-left focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        <Marker task={task} />
        <span className="truncate font-mono text-xs text-foreground">{branch.name}</span>
        {branch.is_head && (
          <span className="flex-shrink-0 rounded border border-primary/40 px-1 text-[9.5px] text-primary">HEAD</span>
        )}
      </button>
      {drift && (
        <span className="flex-shrink-0 font-mono text-[10.5px] text-muted-foreground" title="Rispetto al branch base">
          {drift}
        </span>
      )}
      <TaskActions task={task} bots={bots} onFocusTab={onFocusTab} />
    </li>
  );
}

export default memo(BranchRow);
