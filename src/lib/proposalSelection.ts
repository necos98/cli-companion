import type { TaskSpec } from "../bindings/TaskSpec";

type ProposalTask = Pick<TaskSpec, "id" | "depends_on">;

/** Id dei task della proposta, nell'ordine della proposta (selezione iniziale: tutti). */
export function allTaskIds(tasks: readonly ProposalTask[]): Set<string> {
  return new Set(tasks.map((t) => t.id));
}

/** Parte da `start` e segue `next` finche' trova altri task della proposta. */
function reach(start: string, next: (id: string) => readonly string[]): Set<string> {
  const seen = new Set<string>();
  const pending = [start];
  for (let id = pending.pop(); id !== undefined; id = pending.pop()) {
    if (seen.has(id)) continue;
    seen.add(id);
    pending.push(...next(id));
  }
  return seen;
}

/**
 * Nuova selezione dopo aver spuntato o tolto `id`. Spuntando si aggiungono le
 * sue dipendenze interne alla proposta (a catena); togliendo si tolgono i task
 * che ne dipendono (a catena): la selezione resta sempre accettabile. Le
 * dipendenze verso task fuori dalla proposta non contano.
 */
export function toggleProposalTask(
  tasks: readonly ProposalTask[],
  selected: ReadonlySet<string>,
  id: string,
  checked: boolean,
): Set<string> {
  const byId = new Map(tasks.map((t) => [t.id, t]));
  if (!byId.has(id)) return new Set(selected);
  const result = new Set(selected);
  if (checked) {
    const needs = (taskId: string) => (byId.get(taskId)?.depends_on ?? []).filter((d) => byId.has(d));
    for (const needed of reach(id, needs)) result.add(needed);
  } else {
    const dependents = (taskId: string) => tasks.filter((t) => t.depends_on.includes(taskId)).map((t) => t.id);
    for (const dropped of reach(id, dependents)) result.delete(dropped);
  }
  return result;
}

/** Id da mandare a `proposalDecide`, nell'ordine della proposta. */
export function selectedTaskIds(tasks: readonly ProposalTask[], selected: ReadonlySet<string>): string[] {
  return tasks.filter((t) => selected.has(t.id)).map((t) => t.id);
}

/** Testo del pulsante di accettazione: "Accetta" se sono tutti, altrimenti "Accetta N di M". */
export function acceptLabel(selected: number, total: number): string {
  return selected >= total ? "Accetta" : `Accetta ${selected} di ${total}`;
}
