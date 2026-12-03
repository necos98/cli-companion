import { memo } from "react";
import { ExternalLink } from "lucide-react";
import type { AgentBot } from "../../bindings/AgentBot";
import type { GitPullRequest } from "../../bindings/GitPullRequest";
import type { Task } from "../../lib/board";
import { checksSummary, openablePrUrl, reviewLabel } from "../../lib/gitPullRequests";
import type { ChecksTone } from "../../lib/gitPullRequests";
import { openExternal } from "../../lib/openExternal";
import { cn } from "@/lib/utils";
import BotBadge from "../tasks/BotBadge";
import TaskLinkButton from "./TaskLinkButton";

const CHIP = "inline-flex h-[17px] items-center rounded-full border px-2 text-[10.5px]";

const CHECK_TONE: Record<ChecksTone, string> = {
  ok: "border-status-finished/40 text-status-finished",
  pending: "border-status-running/40 text-status-running",
  fail: "border-destructive/40 text-destructive",
};
const CHECK_MARK: Record<ChecksTone, string> = { ok: "✓", pending: "…", fail: "✕" };

interface PullRequestCardProps {
  pr: GitPullRequest;
  /** Il task che ha aperto la pull request, se esiste ancora nella coda. */
  task: Task | undefined;
  bots: readonly AgentBot[];
  onOpenManager: (taskId: string) => void;
}

/** Card di una pull request aperta: stato, numero, titolo, `head → base`, check, review e task collegato. */
function PullRequestCard({ pr, task, bots, onOpenManager }: PullRequestCardProps) {
  const url = openablePrUrl(pr.url);
  const checks = checksSummary(pr.checks);
  const review = reviewLabel(pr.review);
  return (
    <li className="flex min-w-0 flex-col gap-1 rounded-lg border bg-surface p-2">
      <div className="flex items-center gap-1.5">
        <span
          className={cn(
            CHIP,
            pr.draft ? "border-border-strong text-muted-foreground" : "border-status-finished/40 text-status-finished",
          )}
        >
          {pr.draft ? "bozza" : "● aperta"}
        </span>
        <span className="font-mono text-[11px] text-faint">#{pr.number}</span>
        {url && (
          <button
            type="button"
            onClick={() => openExternal(url)}
            title="Apri su GitHub"
            aria-label={`Apri la pull request #${pr.number} su GitHub`}
            className="ml-auto flex h-6 w-6 items-center justify-center rounded text-text-secondary hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
          >
            <ExternalLink className="h-3 w-3" aria-hidden="true" />
          </button>
        )}
      </div>
      <p className="m-0 break-words text-xs font-medium text-foreground">{pr.title}</p>
      <p className="m-0 truncate font-mono text-[10.5px] text-muted-foreground" title={`${pr.head} → ${pr.base}`}>
        {pr.head} → {pr.base}
      </p>
      <div className="flex flex-wrap items-center gap-1">
        {checks && (
          <span className={cn(CHIP, CHECK_TONE[checks.tone])}>
            <span aria-hidden="true">{CHECK_MARK[checks.tone]}&nbsp;</span>
            {checks.text}
          </span>
        )}
        {review && <span className={cn(CHIP, "border-primary/40 text-primary")}>{review}</span>}
        {task?.bot && <BotBadge bots={bots} id={task.bot} className="text-[10.5px]" />}
        {pr.task_id !== null && (
          <TaskLinkButton title={task?.title ?? null} taskId={pr.task_id} onOpen={onOpenManager} />
        )}
      </div>
    </li>
  );
}

export default memo(PullRequestCard);
