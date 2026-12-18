import { openWorkspace } from "../../app/actions/view";
import { displayStatus, queuedTasks, runningTasks, standbyTasks } from "../../lib/board";
import type { BoardView } from "../../lib/board";
import { nextText, waitingText } from "../../lib/overview";
import { statusWord } from "../../lib/status";
import { runningElapsed } from "../../lib/taskPanel";
import type { Workspace } from "../../lib/tauri";
import { workspaceActivity } from "../../lib/workspaceActivity";
import type { ActivitySignal } from "../../lib/workspaceActivity";
import ActivityDot from "../ActivityDot";
import StatusDot from "../StatusDot";
import StatusState from "../StatusState";
import WorkspaceFavicon from "../WorkspaceFavicon";
import WorkspaceUserLabel from "../WorkspaceUserLabel";

/**
 * Scheda di un workspace: favicon del progetto (o la sua icona, se no le iniziali), nome e pallino di attività
 * con le sue parole (o quante cose aspettano l'utente), task in corso, cosa parte dopo e utente git. Un
 * task al lavoro ha la parola ma non il pallino: accanto a quello del workspace sarebbero due colori per lo
 * stesso stato.
 */
export default function WorkspaceCard({
  ws,
  board,
  waiting,
  signal,
  now,
}: {
  ws: Workspace;
  board: BoardView | undefined;
  waiting: number;
  signal: ActivitySignal;
  now: number;
}) {
  const running = board ? runningTasks(board) : [];
  const queued = board ? queuedTasks(board) : [];
  const held = board ? standbyTasks(board).length : 0;
  const activity = workspaceActivity(signal, now);
  return (
    <button
      type="button"
      onClick={() => openWorkspace(ws.id, "tasks")}
      className="flex flex-col gap-2.5 rounded-[10px] border bg-base p-3.5 text-left transition-colors hover:border-border-strong focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
    >
      <span className="flex items-center gap-2 font-semibold">
        <WorkspaceFavicon workspaceId={ws.id} fallback="initials" name={ws.name} />
        <span className="min-w-0 truncate">{ws.name}</span>
        {activity && <ActivityDot state={activity.state} label={activity.label} />}
        {waiting > 0 ? (
          <span className="ml-auto inline-flex items-center gap-1.5 whitespace-nowrap rounded-full bg-status-attention/15 px-2 py-0.5 text-[11.5px] font-normal text-status-attention">
            <StatusDot tone="wait" />
            {waitingText(waiting)}
          </span>
        ) : (
          activity && (
            // Nascosto agli screen reader: le stesse parole sono già l'etichetta del pallino.
            <span aria-hidden="true" className="ml-auto whitespace-nowrap text-[11px] font-normal text-faint">
              {activity.label}
            </span>
          )
        )}
      </span>
      <span className="flex flex-col gap-1 text-[12.5px] text-text-secondary">
        {running.length > 0 ? (
          running.map((t) => {
            const waits = displayStatus(t) === "question" || displayStatus(t) === "attention";
            return (
              <span key={t.id} className="flex items-center gap-2">
                <span className="min-w-0 flex-1 truncate">
                  #{t.id} {t.title}
                </span>
                {waits ? (
                  <StatusState tone="wait" />
                ) : (
                  <span className="whitespace-nowrap text-[11px] text-status-running">
                    {statusWord("run", runningElapsed(t, now))}
                  </span>
                )}
              </span>
            );
          })
        ) : (
          <span className="text-faint">{board?.paused ? "Coda in pausa" : "Nessun worker al lavoro"}</span>
        )}
      </span>
      <span className="flex items-center gap-3 border-t pt-2 text-xs text-faint">
        <span className="min-w-0 flex-1 truncate">{nextText(queued, held)}</span>
        <WorkspaceUserLabel workspaceId={ws.id} className="max-w-[45%]" />
      </span>
    </button>
  );
}
