import { ChevronDown, ListChecks, Pause, Play } from "lucide-react";
import { openManager, openWorker } from "../../app/actions/view";
import { storeBoard } from "../../app/boards";
import { useStore } from "../../hooks/useStore";
import { formatTaskDuration } from "../../lib/board";
import type { BoardView, Task } from "../../lib/board";
import { api } from "../../lib/tauri";
import { phaseSteps, overlayTitle, waitsForUser, activityLine, currentPhase, PHASE_LABELS } from "../../lib/taskQueue";
import type { OverlayModel } from "../../lib/taskQueue";
import { cn } from "../../lib/utils";
import { queueStore } from "../../stores/queue";
import StatusState from "../StatusState";
import PhaseBars from "../tasks/PhaseBars";
import { useCommand } from "../tasks/useDetailCommand";
import { usePanelNow } from "../tasks/usePanelNow";

interface Props {
  workspaceId: string;
  /** La sessione della chat in cui sta l'overlay: la sua scheda (se è un worker) è evidenziata. */
  tabId: string;
  board: BoardView;
  model: OverlayModel;
}

/*
 * Sotto i 900px di larghezza della chat l'overlay si riduce da solo a pillola (non c'è posto accanto alla
 * conversazione): le classi `@[900px]:` stanno scritte per intero perché Tailwind le trovi nel sorgente.
 */

const ICON_BUTTON =
  "grid h-6 w-6 place-items-center rounded text-faint transition-colors hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-50";

/** Una scheda compatta di un worker: titolo, barre delle fasi, cosa fa, "Aspetta te" se serve l'utente. */
function Card({ workspaceId, task, mine, now }: { workspaceId: string; task: Task; mine: boolean; now: number }) {
  const waiting = waitsForUser(task);
  const phase = PHASE_LABELS[currentPhase(task)];
  return (
    <button
      type="button"
      onClick={() => openWorker(workspaceId, task)}
      title={waiting ? "Aspetta te: apri la sessione del worker" : "Apri la chat del worker"}
      className={cn(
        "flex w-full flex-col gap-1.5 rounded-[9px] border bg-base px-2.5 py-[9px] text-left transition-colors hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
        waiting && "border-status-attention/45",
        mine && "border-faint",
      )}
    >
      <b className="line-clamp-2 break-words text-[12.5px] font-[450] leading-snug">{task.title}</b>
      <StatusState tone={waiting ? "wait" : "run"} elapsed={formatTaskDuration(task, now)} />
      <PhaseBars steps={phaseSteps(task)} waiting={waiting} compact />
      <small
        className={cn("truncate text-[10.5px]", waiting ? "text-status-attention" : "font-mono text-text-secondary")}
      >
        {waiting ? "" : "▸ "}
        {activityLine(task)}
      </small>
      <small className="truncate text-[11px] text-faint">
        {task.model ? `${task.model} · ` : ""}
        {phase}
      </small>
    </button>
  );
}

/**
 * Overlay della coda sulla chat: chi lavora adesso e a che fase è, cosa parte dopo e la pausa, sempre in vista
 * mentre si chatta. Si riduce a pillola; il tempo trascorso si aggiorna al massimo ogni 30 secondi.
 */
export default function QueueOverlay({ workspaceId, tabId, board, model }: Props) {
  const open = useStore(queueStore, (s) => s.overlayOpen);
  const now = usePanelNow(open);
  const { run, busy, error } = useCommand(storeBoard);
  const title = overlayTitle(model);
  const head = (
    <>
      <ListChecks className="h-3.5 w-3.5 flex-shrink-0 text-faint" aria-hidden="true" />
      <span className="truncate">{title}</span>
    </>
  );

  const pill = (
    <button
      type="button"
      onClick={() => queueStore.setOverlayOpen(true)}
      title="Mostra la coda"
      className={cn(
        "flex max-w-full items-center gap-2 rounded-full border bg-surface/95 px-3 py-1.5 text-xs shadow-lg backdrop-blur hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
        open && "@[900px]:hidden",
      )}
    >
      {head}
    </button>
  );

  return (
    <div className="pointer-events-none absolute left-3.5 top-3.5 z-10 flex max-h-[calc(100%-130px)] w-[272px] max-w-[calc(100%-28px)] flex-col items-start">
      <div className="pointer-events-auto max-w-full">{pill}</div>
      {open && (
        <aside
          aria-label="Coda dei task"
          className={cn(
            "pointer-events-auto hidden min-h-0 w-full flex-col overflow-hidden rounded-xl border border-border-strong bg-surface/95 shadow-xl backdrop-blur @[900px]:flex",
          )}
        >
          <div className="flex flex-none items-center gap-2 border-b py-2 pl-3 pr-1.5 text-[12.5px]">
            <span className="flex min-w-0 items-center gap-2">{head}</span>
            <span className="ml-auto flex">
              <button
                type="button"
                disabled={busy}
                onClick={() => void run(() => api.boardSet(workspaceId, { paused: !board.paused }))}
                title={board.paused ? "Riprendi la coda" : "Metti in pausa la coda"}
                aria-label={board.paused ? "Riprendi" : "Pausa"}
                className={ICON_BUTTON}
              >
                {board.paused ? <Play className="h-3.5 w-3.5" /> : <Pause className="h-3.5 w-3.5" />}
              </button>
              <button
                type="button"
                onClick={() => queueStore.setOverlayOpen(false)}
                title="Riduci"
                aria-label="Riduci la coda"
                className={ICON_BUTTON}
              >
                <ChevronDown className="h-3.5 w-3.5" />
              </button>
            </span>
          </div>
          <div className="flex min-h-0 flex-col gap-1.5 overflow-y-auto p-2">
            {error && (
              <p role="alert" className="px-1 text-[11px] text-destructive">
                {error}
              </p>
            )}
            {model.cards.map((task) => (
              <Card key={task.id} workspaceId={workspaceId} task={task} mine={task.session === tabId} now={now} />
            ))}
            {Array.from({ length: model.freeSlots }, (_, i) => (
              <div key={`free-${i}`} className="rounded-[9px] border border-dashed px-2.5 py-[9px] text-xs text-faint">
                {model.paused ? "Coda in pausa" : "Worker libero: prende il prossimo task"}
              </div>
            ))}
            {model.totalNext > 0 && (
              <>
                <div className="px-1 pb-0.5 pt-2 text-[10.5px] font-medium uppercase tracking-[0.07em] text-faint">
                  Dopo
                </div>
                {model.next.map(({ task, position, hold }) => (
                  <button
                    key={task.id}
                    type="button"
                    onClick={() => openManager(workspaceId, { taskId: task.id })}
                    className={cn(
                      "grid w-full grid-cols-[16px_minmax(0,1fr)_auto] items-center gap-2 rounded-md px-1 py-[5px] text-left text-xs text-text-secondary hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
                      hold && "opacity-60",
                    )}
                  >
                    <span className="text-right font-mono text-[10.5px] text-faint">{position}</span>
                    <span className="truncate">{task.title}</span>
                    <span className="font-mono text-[10.5px] text-faint">{hold ?? ""}</span>
                  </button>
                ))}
                {model.moreNext > 0 && (
                  <button
                    type="button"
                    onClick={() => openManager(workspaceId)}
                    className="rounded-md px-1 py-[5px] text-left text-xs text-faint hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
                  >
                    +{model.moreNext} in coda
                  </button>
                )}
              </>
            )}
          </div>
          <button
            type="button"
            onClick={() => openManager(workspaceId)}
            className="w-full flex-none border-t px-3 py-[7px] text-left text-xs text-text-secondary hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
          >
            Apri la coda completa →
          </button>
        </aside>
      )}
    </div>
  );
}
