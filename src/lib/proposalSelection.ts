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

/** Dipendenze di un task che stanno nella stessa proposta. */
function internalDependencies(byId: ReadonlyMap<string, ProposalTask>): (id: string) => string[] {
  return (id) => (byId.get(id)?.depends_on ?? []).filter((d) => byId.has(d));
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
    for (const needed of reach(id, internalDependencies(byId))) result.add(needed);
  } else {
    const dependents = (taskId: string) => tasks.filter((t) => t.depends_on.includes(taskId)).map((t) => t.id);
    for (const dropped of reach(id, dependents)) result.delete(dropped);
  }
  return result;
}

/**
 * Selezione dopo che la proposta e' stata modificata (stesso id, task sostituiti): i task nuovi
 * entrano selezionati, quelli spariti escono e le scelte sugli altri restano. Infine si aggiungono
 * le dipendenze interne dei task selezionati, cosi' la selezione resta accettabile anche se un
 * task tolto dall'utente e' diventato dipendenza di uno scelto.
 */
export function reconcileProposalSelection(
  previous: readonly ProposalTask[],
  tasks: readonly ProposalTask[],
  selected: ReadonlySet<string>,
): Set<string> {
  const known = allTaskIds(previous);
  const needs = internalDependencies(new Map(tasks.map((t) => [t.id, t])));
  const kept = tasks.filter((t) => selected.has(t.id) || !known.has(t.id)).map((t) => t.id);
  const result = new Set<string>();
  for (const id of kept) {
    for (const needed of reach(id, needs)) result.add(needed);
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

/** `taskIds` di `proposalDecide`: `undefined` se sono scelti tutti (si accetta la proposta intera). */
export function decisionTaskIds(tasks: readonly ProposalTask[], selected: ReadonlySet<string>): string[] | undefined {
  const chosen = selectedTaskIds(tasks, selected);
  return chosen.length === tasks.length ? undefined : chosen;
}
