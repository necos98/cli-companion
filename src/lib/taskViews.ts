// Viste della sezione Task: le tre schede (Coda, Bacheca, Piano), la richiesta di apertura che arriva da
// fuori, le colonne della Bacheca e le regole di drag & drop. Funzioni pure a zero dipendenze (solo
// board.ts, taskActions.ts e taskQueue.ts), importabili sia dall'app sia dai test.

import { doneTasks, formatRelative, formatTaskDuration, updatedLabel } from "./board.ts";
import type { Proposal, Task, TaskStatus } from "./board.ts";
import { canDo } from "./taskActions.ts";
import { matchesFilter } from "./taskQueue.ts";
import type { QueueFilter } from "./taskQueue.ts";

// ---------------------------------------------------------------- viste

export type TasksView = "queue" | "board" | "plan";

export const TASKS_VIEWS: readonly { value: TasksView; label: string }[] = [
  { value: "queue", label: "Coda" },
  { value: "board", label: "Bacheca" },
  { value: "plan", label: "Piano" },
];

export const DEFAULT_TASKS_VIEW: TasksView = "queue";

export function isTasksView(v: unknown): v is TasksView {
  return v === "queue" || v === "board" || v === "plan";
}

/**
 * Richiesta di apertura che arriva da fuori (Home, In attesa di te, palette dei comandi): `nonce` cambia a
 * ogni richiesta, così la sezione reagisce anche se è già aperta.
 */
export interface TasksManagerIntent {
  nonce: number;
  /** Seleziona il task e apre il dettaglio. */
  taskId?: string;
  roadmap?: { kind: "goal" | "milestone"; id: string };
  /** Apre il dialogo "Nuovo task". */
  newTask?: boolean;
}

// ---------------------------------------------------------------- Bacheca

/** Le colonne: i task in stand-by stanno in "Da fare", con il loro segno. */
export type KanbanColumnKey = Exclude<TaskStatus, "standby">;

/** La colonna di un task nella Bacheca. */
export function kanbanColumnOf(status: TaskStatus): KanbanColumnKey {
  return status === "standby" ? "queued" : status;
}

/** Una colonna per stato (i Fatti sono quelli degli ultimi 7 giorni, dal più recente). */
export interface KanbanColumns extends Record<KanbanColumnKey, Task[]> {
  /** Fatti più vecchi di 7 giorni, non mostrati. */
  doneOlder: number;
}

/**
 * Colonne della Bacheca; "Da fare" resta nell'ordine di partenza, con in fondo i task in stand-by (non
 * partono finché non si rilasciano).
 */
export function kanbanColumns(tasks: Task[], now: number): KanbanColumns {
  const done = doneTasks({ tasks }, now);
  const doneAll = tasks.filter((t) => t.status === "done").length;
  return {
    queued: [...tasks.filter((t) => t.status === "queued"), ...tasks.filter((t) => t.status === "standby")],
    running: tasks.filter((t) => t.status === "running"),
    done,
    failed: tasks.filter((t) => t.status === "failed").sort((a, b) => b.updated_at - a.updated_at),
    doneOlder: doneAll - done.length,
  };
}

/** La colonna "Da accettare": le proposte da mostrare e quanti task contengono in tutto. */
export interface ProposalsToAccept {
  proposals: Proposal[];
  taskCount: number;
}

/**
 * Le proposte di task che passano il filtro, dalla più vecchia. Basta che lo passi un task: la proposta si
 * mostra (e si conta) sempre intera, così non si accetta qualcosa che non si vede.
 */
export function proposalsToAccept(proposals: readonly Proposal[], filter: QueueFilter): ProposalsToAccept {
  const shown = proposals
    .filter((p) => p.tasks.some((spec) => matchesFilter(spec, filter)))
    .sort((a, b) => a.created_at - b.created_at);
  return { proposals: shown, taskCount: shown.reduce((n, p) => n + p.tasks.length, 0) };
}

/** Cosa fa il rilascio di un task trascinato sulla coda. */
export type DragIntent = "reorder" | "retry";

/** Cosa farebbe trascinare il task sulla coda, secondo il backend; null = non si trascina. */
export function dragIntent(task: Pick<Task, "can_reorder" | "allowed_actions">): DragIntent | null {
  if (task.can_reorder) return "reorder";
  return canDo(task, "retry") ? "retry" : null;
}

/** La sola colonna "Da fare" accetta drop, da un task che si può riordinare o riprovare. */
export function acceptsDrop(intent: DragIntent | null, column: KanbanColumnKey): boolean {
  return column === "queued" && intent !== null;
}

/**
 * Nuova posizione di un Da fare trascinato sulla coda `queueIds` (ordine
 * completo): prima o dopo `overId` (null = in fondo). `beforeId` è
 * l'argomento di `task_move`; null se il drop non cambia l'ordine.
 */
export function reorderTarget(
  queueIds: string[],
  draggedId: string,
  overId: string | null,
  after: boolean,
): { beforeId: string | null } | null {
  if (!queueIds.includes(draggedId) || overId === draggedId) return null;
  const rest = queueIds.filter((id) => id !== draggedId);
  const at = overId === null ? -1 : rest.indexOf(overId);
  const idx = at === -1 ? rest.length : at + (after ? 1 : 0);
  const order = [...rest.slice(0, idx), draggedId, ...rest.slice(idx)];
  if (order.every((id, i) => id === queueIds[i])) return null;
  return { beforeId: order[idx + 1] ?? null };
}

/** Parti della riga di meta di una card: modello, tentativo, tempo o esito. */
export function kanbanMeta(task: Task, now: number): string[] {
  const parts: string[] = [];
  if (task.model) parts.push(task.model);
  switch (task.status) {
    case "queued":
    case "standby":
      if (task.attempts > 0) parts.push(`tentativo ${task.attempts + 1}`);
      break;
    case "running": {
      const d = formatTaskDuration(task, now);
      if (d) parts.push(d);
      break;
    }
    case "done":
      parts.push(formatRelative(task.finished_at ?? task.updated_at, now));
      break;
    case "failed":
      if (task.attempts > 0) parts.push(`tentativo ${task.attempts}`);
      parts.push(updatedLabel(task, now));
      break;
  }
  return parts;
}
