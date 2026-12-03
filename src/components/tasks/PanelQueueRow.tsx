import { useEffect, useRef, useState } from "react";
import { ArrowUpToLine, ExternalLink, X } from "lucide-react";
import { ACTION_LABELS, queueHoldLabel } from "../../lib/board";
import type { Task, TaskAction } from "../../lib/board";
import { queueDeleteQuestion, queueQuickActions, queueSubtitle } from "../../lib/taskPanel";
import { isReview } from "../../lib/review";
import { isPlan } from "../../lib/plan";
import type { AgentBot } from "../../bindings/AgentBot";
import { ReviewBadge } from "./ReviewBadges";
import { PlanBadge } from "./PlanBadge";
import BotBadge from "./BotBadge";

interface PanelQueueRowProps {
  task: Task;
  /** Posizione nella coda (da 0). */
  index: number;
  /** Tutti i task della board (per i titoli di "attende X"). */
  allTasks: Task[];
  bots: readonly AgentBot[];
  onOpen: (taskId: string) => void;
  /** Esegue un'azione del task (`task_action`). */
  onAction: (taskId: string, action: TaskAction) => void;
}

const QUICK_BUTTON =
  "flex h-6 w-6 items-center justify-center rounded text-text-secondary hover:bg-border hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring";

/** Il focus e' finito sul documento perche' l'elemento che lo aveva e' stato smontato. */
function focusIsLost(): boolean {
  return document.activeElement === null || document.activeElement === document.body;
}

/**
 * Contenuto di una riga della coda (la maniglia e il drag stanno in `PanelQueue`): numero, titolo con
 * il motivo dell'attesa e, al passaggio del mouse o col focus, le azioni rapide in cima / apri / elimina.
 * Elimina chiede conferma in linea.
 */
export default function PanelQueueRow({ task, index, allTasks, bots, onOpen, onAction }: PanelQueueRowProps) {
  const [confirming, setConfirming] = useState(false);
  const sub = queueSubtitle(task, queueHoldLabel(task, allTasks));
  const { toTop, remove } = queueQuickActions(task, index);
  const deleteButton = useRef<HTMLButtonElement>(null);
  const openButton = useRef<HTMLButtonElement>(null);
  // Chiusa la conferma (Annulla, Esc o eliminazione non riuscita) il focus torna su chi l'ha aperta.
  const refocusDelete = useRef(false);
  // "In cima" sparisce quando il task arriva primo: il focus passa ad "Apri" della stessa riga.
  const movingToTop = useRef(false);

  const closeConfirm = () => {
    refocusDelete.current = true;
    setConfirming(false);
  };

  useEffect(() => {
    if (confirming || !refocusDelete.current) return;
    refocusDelete.current = false;
    deleteButton.current?.focus();
  }, [confirming]);

  useEffect(() => {
    if (toTop || !movingToTop.current) return;
    movingToTop.current = false;
    if (focusIsLost()) openButton.current?.focus();
  }, [toTop]);

  return (
    <>
      <span className="w-3 flex-shrink-0 font-mono text-[11px] text-muted-foreground">{index + 1}</span>
      <button
        type="button"
        onClick={() => onOpen(task.id)}
        title={sub ? `${task.title}\n${sub}` : task.title}
        className="flex min-w-0 flex-1 flex-col gap-0.5 rounded text-left focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
      >
        <span className="flex min-w-0 items-center gap-1.5">
          <span className="truncate text-[13px] text-text-secondary">{task.title}</span>
          {isReview(task) && <ReviewBadge className="text-[10px]" />}
          {isPlan(task) && <PlanBadge className="text-[10px]" />}
          <BotBadge bots={bots} id={task.bot} className="text-[10px]" />
        </span>
        {sub && <span className="truncate text-[11px] text-muted-foreground">{sub}</span>}
      </button>
      {confirming && remove ? (
        <div
          role="alertdialog"
          aria-label={`Elimina ${task.title}`}
          onKeyDown={(e) => {
            // Esc annulla la conferma senza arrivare al pannello (dove restringerebbe la larghezza).
            if (e.key !== "Escape") return;
            e.stopPropagation();
            closeConfirm();
          }}
          className="absolute inset-y-0 right-0 z-10 flex items-center gap-1.5 rounded-md bg-surface-2 pl-2 pr-1 text-[11px]"
        >
          <span>{queueDeleteQuestion(remove, task.cascade.dependents.length)}</span>
          <button
            type="button"
            autoFocus
            onClick={() => {
              closeConfirm();
              onAction(task.id, remove);
            }}
            className="rounded bg-destructive px-1.5 py-0.5 font-medium text-white focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
          >
            {ACTION_LABELS[remove]}
          </button>
          <button
            type="button"
            onClick={closeConfirm}
            className="rounded px-1.5 py-0.5 hover:bg-border focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
          >
            Annulla
          </button>
        </div>
      ) : (
        <div className="absolute inset-y-0 right-0 flex items-center gap-0.5 rounded-md bg-surface-2 px-1 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
          {toTop && (
            <button
              type="button"
              title={ACTION_LABELS.to_top}
              aria-label={`${ACTION_LABELS.to_top}: ${task.title}`}
              onClick={() => {
                movingToTop.current = true;
                onAction(task.id, "to_top");
              }}
              className={QUICK_BUTTON}
            >
              <ArrowUpToLine className="h-3 w-3" aria-hidden="true" />
            </button>
          )}
          <button
            ref={openButton}
            type="button"
            title="Apri"
            aria-label={`Apri ${task.title}`}
            onClick={() => onOpen(task.id)}
            className={QUICK_BUTTON}
          >
            <ExternalLink className="h-3 w-3" aria-hidden="true" />
          </button>
          {remove && (
            <button
              ref={deleteButton}
              type="button"
              title={ACTION_LABELS.delete}
              aria-label={`${ACTION_LABELS.delete}: ${task.title}`}
              onClick={() => setConfirming(true)}
              className={`${QUICK_BUTTON} hover:text-destructive`}
            >
              <X className="h-3 w-3" aria-hidden="true" />
            </button>
          )}
        </div>
      )}
    </>
  );
}
