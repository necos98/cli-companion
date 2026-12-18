import { useState } from "react";
import { Loader2, Pause, RotateCcw, SquareTerminal } from "lucide-react";
import { focusTerminal, openManager } from "../../app/actions/view";
import { storeBoard } from "../../app/boards";
import { workspaceUpdated } from "../../app/actions/workspaces";
import { useStore } from "../../hooks/useStore";
import { useTaskAgents } from "../../hooks/useTaskAgents";
import { ACTION_LABELS } from "../../lib/board";
import { attentionInfo } from "../../lib/inbox";
import type { InboxItem } from "../../lib/inbox";
import { canDo } from "../../lib/taskActions";
import { failureReason } from "../../lib/taskPanel";
import { api } from "../../lib/tauri";
import type { Workspace } from "../../lib/tauri";
import { boardsStore } from "../../stores/boards";
import { tabsStore } from "../../stores/tabs";
import ProjectProposalCard from "../project/ProjectProposalCard";
import WorkerQuestionForm from "../questions/WorkerQuestionForm";
import ProposalCard from "../tasks/ProposalCard";
import SettingsProposalCard from "../tasks/SettingsProposalCard";

export const BTN =
  "inline-flex h-7 items-center gap-1.5 rounded-md border px-2.5 text-[12.5px] transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 [&_svg]:size-3.5";
export const BTN_PRIMARY = `${BTN} border-primary bg-primary font-medium text-primary-foreground hover:bg-white`;
export const BTN_SECONDARY = `${BTN} border-border-strong bg-surface text-foreground hover:bg-surface-2`;

const QUOTE =
  "m-0 max-w-[68ch] whitespace-pre-wrap break-words border-l-2 border-border-strong py-0.5 pl-3 text-text-secondary";

/** Esegue l'azione primaria di una voce che porta altrove (sessione o task). */
export function goTo(item: InboxItem): void {
  if (item.sessionKey) focusTerminal(item.sessionKey);
  else if (item.taskId) openManager(item.workspaceId, { taskId: item.taskId });
}

/** Domanda di un worker: si risponde da qui, o nella sua sessione. */
function QuestionBody({ item }: { item: InboxItem }) {
  const task = item.source.kind === "task" ? item.source.task : null;
  if (!task?.question) return null;
  return (
    <>
      <div className="max-w-[68ch] text-[13px]">
        <WorkerQuestionForm workspaceId={item.workspaceId} task={task} question={task.question} />
      </div>
      <div className="flex flex-wrap gap-1.5">
        <button type="button" onClick={() => goTo(item)} className={BTN_SECONDARY}>
          <SquareTerminal aria-hidden="true" />
          {item.actionLabel}
        </button>
      </div>
    </>
  );
}

/** Permesso o attesa di un worker: si risponde nella sua sessione, non da qui. */
function WaitingBody({ item }: { item: InboxItem }) {
  if (item.source.kind !== "task") return null;
  const info = attentionInfo(item.source.task);
  return (
    <>
      {info.text && <p className={QUOTE}>{info.text}</p>}
      <div className="flex flex-wrap gap-1.5">
        <button type="button" onClick={() => goTo(item)} className={BTN_PRIMARY}>
          <SquareTerminal aria-hidden="true" />
          {item.actionLabel}
        </button>
      </div>
      <p className="m-0 text-[12.5px] text-faint">Rispondi nella sessione del worker: la voce si chiude da sola.</p>
    </>
  );
}

/**
 * Task fallito: motivo, Riprova (lo rimette in coda), Riprova in stand-by (torna da fare ma parte solo al
 * rilascio) e Apri log (la sessione del worker, o il task).
 */
function FailedBody({ item }: { item: InboxItem }) {
  const [busy, setBusy] = useState<"retry" | "retry_standby" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const session = item.source.kind === "task" ? item.source.task.session : null;
  const tabOpen = useStore(tabsStore, (s) => session !== null && s.some((t) => t.key === session));
  if (item.source.kind !== "task") return null;
  const task = item.source.task;
  const reason = failureReason(task);

  const retry = async (action: "retry" | "retry_standby") => {
    setBusy(action);
    setError(null);
    try {
      storeBoard(await api.taskAction(item.workspaceId, task.id, action));
    } catch (e) {
      setError(String(e));
      setBusy(null);
    }
  };

  return (
    <>
      {reason && <p className={QUOTE}>{reason}</p>}
      {error && (
        <p role="alert" className="m-0 break-words text-[12px] text-destructive">
          {error}
        </p>
      )}
      <div className="flex flex-wrap gap-1.5">
        <button type="button" disabled={busy !== null} onClick={() => void retry("retry")} className={BTN_PRIMARY}>
          {busy === "retry" ? (
            <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden="true" />
          ) : (
            <RotateCcw aria-hidden="true" />
          )}
          {ACTION_LABELS.retry}
        </button>
        {canDo(task, "retry_standby") && (
          <button
            type="button"
            disabled={busy !== null}
            title="Torna da fare ma non parte finché non lo rilasci"
            onClick={() => void retry("retry_standby")}
            className={BTN_SECONDARY}
          >
            {busy === "retry_standby" ? (
              <Loader2 className="animate-spin motion-reduce:animate-none" aria-hidden="true" />
            ) : (
              <Pause aria-hidden="true" />
            )}
            {ACTION_LABELS.retry_standby}
          </button>
        )}
        {tabOpen && session ? (
          <button type="button" onClick={() => focusTerminal(session)} className={BTN_SECONDARY}>
            <SquareTerminal aria-hidden="true" />
            Apri log
          </button>
        ) : (
          <button
            type="button"
            onClick={() => openManager(item.workspaceId, { taskId: task.id })}
            className={BTN_SECONDARY}
          >
            Apri il task
          </button>
        )}
      </div>
    </>
  );
}

/** Proposta di task: si decide qui, tutta o in parte, con la card di sempre. */
function TaskProposalBody({
  item,
  workspace,
  showFullSpecs,
}: {
  item: InboxItem;
  workspace: Workspace;
  showFullSpecs?: boolean;
}) {
  const board = useStore(boardsStore, (s) => s.boards[item.workspaceId]);
  const agents = useTaskAgents(workspace);
  if (item.source.kind !== "task-proposal" || !board) return null;
  return (
    <ProposalCard
      workspaceId={item.workspaceId}
      proposal={item.source.proposal}
      board={board}
      agents={agents}
      onBoard={storeBoard}
      onOpenAll={showFullSpecs ? undefined : () => openManager(item.workspaceId)}
      showFullSpecs={showFullSpecs}
    />
  );
}

/** Corpo di una voce aperta: cosa serve per decidere o andare dove si decide. */
export default function InboxCardBody({
  item,
  workspace,
  showFullSpecs,
}: {
  item: InboxItem;
  workspace: Workspace;
  showFullSpecs?: boolean;
}) {
  switch (item.kind) {
    case "question":
      return <QuestionBody item={item} />;
    case "permission":
    case "waiting":
      return <WaitingBody item={item} />;
    case "session":
      return (
        <div className="flex flex-wrap gap-1.5">
          <button type="button" onClick={() => goTo(item)} className={BTN_PRIMARY}>
            <SquareTerminal aria-hidden="true" />
            {item.actionLabel}
          </button>
        </div>
      );
    case "failed":
      return <FailedBody item={item} />;
    case "task-proposal":
      return <TaskProposalBody item={item} workspace={workspace} showFullSpecs={showFullSpecs} />;
    case "settings-proposal":
      return item.source.kind === "settings-proposal" ? (
        <SettingsProposalCard
          workspaceId={item.workspaceId}
          proposal={item.source.proposal}
          onBoard={storeBoard}
          onWorkspace={workspaceUpdated}
        />
      ) : null;
    case "project-proposal":
      return item.source.kind === "project-proposal" ? (
        <ProjectProposalCard workspaceId={item.workspaceId} proposal={item.source.proposal} />
      ) : null;
  }
}
