import { useState } from "react";
import type { MouseEventHandler } from "react";
import { ChevronDown, ClipboardCheck, Loader2 } from "lucide-react";
import { openManager } from "../../app/actions/view";
import { workspaceUpdated } from "../../app/actions/workspaces";
import { storeBoard } from "../../app/boards";
import { storeProject } from "../../app/project";
import { displayStatus, statusLabel } from "../../lib/board";
import type { BoardView } from "../../lib/board";
import { projectProposalSummary, proposalNeedsReview, proposalTaskProgress } from "../../lib/chatProposals";
import type { ChatProposal } from "../../lib/chatProposals";
import type { InboxItem } from "../../lib/inbox";
import { api } from "../../lib/tauri";
import type { Workspace } from "../../lib/tauri";
import InboxCardBody from "../inbox/InboxCardBody";
import { Button } from "../ui/button";
import { Dialog, DialogBody, DialogContent, DialogTitle } from "../ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "../ui/dropdown-menu";

const LABEL = {
  task: "Task",
  settings: "Impostazioni",
  project: "Piano",
};

function pendingPreview({ source }: InboxItem): string | undefined {
  switch (source.kind) {
    case "task-proposal":
      return source.proposal.tasks.length > 1
        ? source.proposal.tasks
            .slice(0, 2)
            .map((task) => task.title)
            .join(" · ")
        : undefined;
    case "settings-proposal":
      return source.proposal.reason;
    case "project-proposal":
      return projectProposalSummary(source.proposal);
    default:
      return undefined;
  }
}

type Decision = "accept" | "discard" | "standby";

async function decide(item: InboxItem, decision: Decision) {
  const ws = item.workspaceId;
  const accept = decision !== "discard";
  switch (item.source.kind) {
    case "task-proposal":
      storeBoard(await api.proposalDecide(ws, item.source.proposal.id, accept, undefined, decision === "standby"));
      break;
    case "settings-proposal": {
      const result = await api.settingsProposalDecide(ws, item.source.proposal.id, accept);
      if (result.workspace) workspaceUpdated(result.workspace);
      storeBoard(result.board);
      break;
    }
    case "project-proposal":
      storeProject(await api.projectProposalDecide(ws, item.source.proposal.id, accept));
      break;
  }
}

interface CardProps {
  proposal: ChatProposal;
  board: BoardView | null;
  openDetail: MouseEventHandler<HTMLButtonElement>;
}

/** Un riepilogo compatto, con le decisioni già prese e lo stato della coda. */
export default function ChatProposalCard({ proposal, board, openDetail }: CardProps) {
  const [busy, setBusy] = useState<Decision | null>(null);
  const [error, setError] = useState<string | null>(null);
  const pending = proposal.pending;
  const history = proposal.history;
  const preview = pending ? pendingPreview(pending) : undefined;
  const sensitive = pending ? proposalNeedsReview(pending) : false;
  const progress =
    history?.kind === "task" && history.decision === "accepted"
      ? proposalTaskProgress(history, board?.tasks ?? [])
      : null;
  const title = pending?.title ?? (history ? history.title || LABEL[history.kind] : "");
  const status = pending
    ? sensitive
      ? "Verifica richiesta"
      : "Da decidere"
    : history?.decision === "discarded"
      ? "Scartata"
      : history?.kind === "task"
        ? history.standby
          ? "Accettata in stand-by"
          : "Accettata"
        : "Applicata";

  const choose = async (item: InboxItem, decision: Decision) => {
    setBusy(decision);
    setError(null);
    try {
      await decide(item, decision);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };
  const running = progress?.visible.filter((task) => task.status === "running").length ?? 0;
  const standby = progress?.visible.filter((task) => task.status === "standby").length ?? 0;
  const queued = progress?.visible.filter((task) => task.status === "queued").length ?? 0;
  const statusDetails =
    progress &&
    [
      `${progress.successful}/${progress.total} completati`,
      running > 0 ? `${running} in corso` : "",
      queued > 0 ? `${queued} in coda` : "",
      standby > 0 ? `${standby} in stand-by` : "",
      progress.unsuccessful > 0 ? `${progress.unsuccessful} con problemi` : "",
      progress.missing > 0 ? `${progress.missing} non più in coda` : "",
      history && history.proposed_task_count > progress.total
        ? `${history.proposed_task_count - progress.total} scartati`
        : "",
    ]
      .filter(Boolean)
      .join(" · ");

  if (!pending) {
    const finished = progress ? progress.successful + progress.unsuccessful : 0;
    return (
      <article aria-label={title} className="flex flex-col gap-1 rounded-lg border px-3 py-1.5">
        <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
          <ClipboardCheck className="size-3.5 text-muted-foreground" aria-hidden="true" />
          <p className="min-w-[7rem] flex-1 truncate font-medium" title={title}>
            {title}
          </p>
          <span className="text-[11px] text-muted-foreground">{statusDetails || status}</span>
          {progress && (
            <Button type="button" size="sm" variant="ghost" className="h-6 px-2" onClick={openDetail}>
              {progress.visible.some((task) => task.report) ? "Task e report" : "Dettagli"}
            </Button>
          )}
        </div>
        {running > 0 && progress && (
          <div
            role="progressbar"
            aria-label="Task conclusi"
            aria-valuemin={0}
            aria-valuemax={progress.total}
            aria-valuenow={finished}
            className="h-1 overflow-hidden rounded-full bg-surface-2"
          >
            <div className="h-full bg-primary" style={{ width: `${(finished / progress.total) * 100}%` }} />
          </div>
        )}
      </article>
    );
  }

  return (
    <article aria-label={title} className="flex flex-col gap-1.5 rounded-lg border bg-surface px-3 py-2.5">
      <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5 text-[11px] text-muted-foreground">
        <ClipboardCheck className="size-3.5 self-center text-primary" aria-hidden="true" />
        <span>{pending.label}</span>
        <span className={sensitive ? "text-status-attention" : undefined}>{status}</span>
      </div>
      <div className="flex flex-wrap items-start gap-x-3 gap-y-1">
        <div className="min-w-[8rem] flex-1">
          <p className="line-clamp-2 break-words text-xs font-medium">{title}</p>
          {preview && <p className="line-clamp-1 break-words text-[11px] text-muted-foreground">{preview}</p>}
        </div>
        <div className="flex flex-wrap gap-1">
          <Button
            type="button"
            size="sm"
            variant="ghost"
            className="h-6 px-2"
            onClick={openDetail}
            disabled={busy !== null}
          >
            {sensitive ? "Rivedi" : "Dettagli"}
          </Button>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            className="h-6 px-2"
            disabled={busy !== null}
            onClick={() => void choose(pending, "discard")}
          >
            {busy === "discard" && <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden="true" />}
            Scarta
          </Button>
          {!sensitive && (
            <Button
              type="button"
              size="sm"
              className="h-6 px-2"
              disabled={busy !== null}
              onClick={() => void choose(pending, "accept")}
            >
              {busy === "accept" && <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden="true" />}
              {pending.source.kind === "task-proposal" ? "Accetta" : "Applica"}
            </Button>
          )}
          {pending.source.kind === "task-proposal" && (
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  className="h-6 px-1"
                  aria-label="Altre azioni"
                  disabled={busy !== null}
                >
                  {busy === "standby" ? (
                    <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden="true" />
                  ) : (
                    <ChevronDown aria-hidden="true" />
                  )}
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem onSelect={() => void choose(pending, "standby")}>
                  Accetta in stand-by
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          )}
        </div>
      </div>
      {error && (
        <p role="alert" className="break-words text-[11px] text-destructive">
          {error}
        </p>
      )}
    </article>
  );
}

export function ChatProposalDetail({
  proposal,
  workspace,
  board,
  onClose,
  onClosed,
}: {
  proposal?: ChatProposal;
  workspace: Workspace;
  board: BoardView | null;
  onClose: () => void;
  onClosed: () => void;
}) {
  const history = proposal?.history;
  const pending = proposal?.pending;
  const progress = history?.task_ids.length ? proposalTaskProgress(history, board?.tasks ?? []) : null;
  const title = pending?.title ?? history?.title ?? "Proposta";
  return (
    <Dialog
      open={!!proposal}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <DialogContent
        aria-describedby={undefined}
        className="inset-auto inset-y-0 right-0 w-full max-w-[430px] gap-3 p-4 sm:rounded-none"
        onEscapeKeyDown={onClose}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          onClosed();
        }}
      >
        <DialogTitle className="break-words pr-8 text-base leading-snug">{title}</DialogTitle>
        <DialogBody className="gap-2">
          {pending && <InboxCardBody item={pending} workspace={workspace} showFullSpecs />}
          {progress && (
            <ul className="space-y-1.5" aria-label="Task accettati">
              {progress.visible.map((task) => (
                <li
                  key={task.id}
                  className="flex flex-wrap items-center justify-between gap-1 rounded-md border bg-surface px-2.5 py-1.5"
                >
                  <div className="min-w-0 flex-1 break-words text-xs">
                    <p className="font-medium">{task.title}</p>
                    <p className="text-muted-foreground">{statusLabel(displayStatus(task))}</p>
                  </div>
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    className="h-6 px-2"
                    onClick={() => {
                      onClose();
                      openManager(workspace.id, { taskId: task.id });
                    }}
                  >
                    {task.report ? "Apri report" : "Apri task"}
                  </Button>
                </li>
              ))}
              {progress.visible.length < progress.total && (
                <li className="text-xs text-muted-foreground">
                  {progress.total - progress.visible.length} task non più in coda
                </li>
              )}
            </ul>
          )}
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
