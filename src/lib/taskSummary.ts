// Riepilogo e "fatti di recente" della tab Task del pannello. Funzioni pure a
// zero dipendenze di UI, importabili sia dall'app sia dai test `node --test`:
// il tempo e' passato dal chiamante.

import { doneTasks, finishedAt, isParallel, pendingProposals, prUrl, queuedTasks, runningTasks } from "./board.ts";
import type { BoardView, DeliveryMode, Task } from "./board.ts";

/** Quanti task fatti mostra la sezione "Fatti di recente". */
export const RECENT_DONE_LIMIT = 3;

type SummarySource = Pick<BoardView, "tasks" | "proposals" | "settings_proposals" | "max_parallel" | "delivery">;

export interface TaskSummary {
  running: number;
  /** Limite dei task in parallelo; null se la consegna e' seriale (il limite non si mostra). */
  maxParallel: number | null;
  queued: number;
  proposals: number;
  doneToday: number;
}

/** Inizio del giorno locale di `now`. */
function startOfDay(now: number): number {
  const d = new Date(now);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** I quattro contatori in cima alla tab Task. */
export function taskSummary(board: SummarySource, now: number): TaskSummary {
  const today = startOfDay(now);
  return {
    running: runningTasks(board).length,
    maxParallel: board.delivery && isParallel(board.delivery) ? board.max_parallel : null,
    queued: queuedTasks(board).length,
    proposals: pendingProposals(board),
    doneToday: doneTasks(board, now, null).filter((t) => finishedAt(t) >= today).length,
  };
}

export interface RecentDone {
  /** Task fatti negli ultimi `DONE_RECENT_DAYS` giorni. */
  total: number;
  /** I piu' recenti, al massimo `RECENT_DONE_LIMIT`. */
  items: Task[];
}

/** I fatti piu' recenti del pannello, dal piu' recente. */
export function recentDone(board: Pick<BoardView, "tasks">, now: number): RecentDone {
  const done = doneTasks(board, now);
  return { total: done.length, items: done.slice(0, RECENT_DONE_LIMIT) };
}

export interface DeliveryOutcome {
  /** "unito", "PR #42", ... */
  label: string;
  /** Link della PR, se c'e'. */
  url: string | null;
}

const COMMIT_OUTCOME: Record<DeliveryMode, string> = {
  local_merge: "unito",
  push: "pubblicato",
  commit: "commit",
  pr: "commit",
};

const PR_NUMBER = /\/pull\/(\d+)/;

/**
 * Esito della consegna di un task fatto: la PR (col suo numero) se c'e', altrimenti
 * cosa e' successo al commit nella modalita' di consegna del workspace; null se il
 * report non ha ne' PR ne' commit.
 */
export function deliveryOutcome(task: Pick<Task, "report">, mode: DeliveryMode | undefined): DeliveryOutcome | null {
  const url = prUrl(task);
  if (url) {
    const number = PR_NUMBER.exec(url)?.[1];
    return { label: number ? `PR #${number}` : "PR", url };
  }
  if (task.report?.commit) return { label: COMMIT_OUTCOME[mode ?? "commit"], url: null };
  return null;
}
