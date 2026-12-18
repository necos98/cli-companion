// Trasferimento della configurazione (App › Backup e trasferimento): le scelte fatte su un import, la richiesta da
// mandare al backend e i testi. File a zero dipendenze, testato da tests/transfer.test.mjs.

import type { TransferAction } from "../bindings/TransferAction.ts";
import type { TransferImportRequest } from "../bindings/TransferImportRequest.ts";
import type { TransferImportSummary } from "../bindings/TransferImportSummary.ts";
import type { TransferOutcome } from "../bindings/TransferOutcome.ts";
import type { TransferPlace } from "../bindings/TransferPlace.ts";
import type { TransferPlannedWorkspace } from "../bindings/TransferPlannedWorkspace.ts";
import type { TransferRootMapping } from "../bindings/TransferRootMapping.ts";

/** Cosa fare di un workspace del file. `clone` e `later` lo importano entrambi fra quelli da completare. */
export type RowChoice = "import" | "clone" | "later" | "skip" | "keep" | "update";

/** Le scelte dell'utente su un import aperto; ciò che non compare segue la proposta. */
export interface ImportDraft {
  replace: boolean;
  mappings: readonly TransferRootMapping[];
  /** Cartelle scelte a mano, per id del workspace nel file. */
  places: Readonly<Record<string, TransferPlace>>;
  actions: Readonly<Record<string, TransferAction>>;
  /** I workspace da clonare appena finito l'import. */
  clones: readonly string[];
}

export function newDraft(replace: boolean): ImportDraft {
  return { replace, mappings: [], places: {}, actions: {}, clones: [] };
}

export const isSamePlace = (a: TransferPlace, b: TransferPlace): boolean =>
  a.kind === b.kind && a.path === b.path && (a.distro ?? null) === (b.distro ?? null);

/** La radice `from` ora sta in `to`; `null`, o la stessa cartella, toglie il cambio. */
export function withMapping(draft: ImportDraft, from: TransferPlace, to: TransferPlace | null): ImportDraft {
  const others = draft.mappings.filter((m) => !isSamePlace(m.from, from));
  return { ...draft, mappings: to === null || isSamePlace(from, to) ? others : [...others, { from, to }] };
}

export function mappedRoot(draft: ImportDraft, from: TransferPlace): TransferPlace | null {
  return draft.mappings.find((m) => isSamePlace(m.from, from))?.to ?? null;
}

const without = <T>(record: Readonly<Record<string, T>>, id: string): Record<string, T> =>
  Object.fromEntries(Object.entries(record).filter(([key]) => key !== id));

/** La cartella scelta a mano per un workspace; `null` = di nuovo quella ricavata dalle radici. */
export function withPlace(draft: ImportDraft, id: string, place: TransferPlace | null): ImportDraft {
  const others = without(draft.places, id);
  return { ...draft, places: place === null ? others : { ...others, [id]: place } };
}

const ROW_CHOICES: Record<TransferOutcome, readonly RowChoice[]> = {
  found: ["import", "skip"],
  clone: ["later", "clone", "skip"],
  choose: ["later", "skip"],
  existing: ["keep", "update"],
};

/** Le scelte possibili per un workspace; la prima è quella proposta. */
export const rowChoices = (outcome: TransferOutcome): readonly RowChoice[] => ROW_CHOICES[outcome];

const CHOICE_ACTIONS: Partial<Record<RowChoice, TransferAction>> = { skip: "skip", update: "update" };

export function withRowChoice(draft: ImportDraft, id: string, choice: RowChoice): ImportDraft {
  const actions = without(draft.actions, id);
  const action = CHOICE_ACTIONS[choice];
  if (action) actions[id] = action;
  const clones = draft.clones.filter((other) => other !== id);
  return { ...draft, actions, clones: choice === "clone" ? [...clones, id] : clones };
}

/** La scelta in vigore: una che non vale più per il nuovo esito torna quella proposta. */
export function rowChoice(draft: ImportDraft, { id, outcome }: TransferPlannedWorkspace): RowChoice {
  const choices = rowChoices(outcome);
  const action = draft.actions[id];
  const wanted = action === "skip" || action === "update" ? action : draft.clones.includes(id) ? "clone" : choices[0];
  return choices.includes(wanted) ? wanted : choices[0];
}

/** I workspace del piano che si possono clonare e per cui non si è scelto altro. */
export function cloneable(draft: ImportDraft, plan: readonly TransferPlannedWorkspace[]): string[] {
  return plan.filter((p) => p.outcome === "clone" && rowChoice(draft, p) !== "skip").map((p) => p.id);
}

/** Sceglie (o toglie) la clonazione di tutti quelli che si possono clonare. */
export function withAllClones(
  draft: ImportDraft,
  plan: readonly TransferPlannedWorkspace[],
  clone: boolean,
): ImportDraft {
  return cloneable(draft, plan).reduce((d, id) => withRowChoice(d, id, clone ? "clone" : "later"), draft);
}

export function importRequest(draft: ImportDraft): TransferImportRequest {
  const ids = [...new Set([...Object.keys(draft.places), ...Object.keys(draft.actions)])];
  return {
    replace: draft.replace,
    mappings: [...draft.mappings],
    workspaces: ids.map((id) => ({ id, place: draft.places[id] ?? null, action: draft.actions[id] ?? null })),
  };
}

/** I workspace da completare (id su questo PC) di cui è stata scelta la clonazione. */
export function clonesToStart(
  draft: ImportDraft,
  plan: readonly TransferPlannedWorkspace[],
  summary: Pick<TransferImportSummary, "pending">,
): string[] {
  const chosen = new Set(plan.filter((p) => rowChoice(draft, p) === "clone").map((p) => p.id));
  return summary.pending.filter((p) => chosen.has(p.exported_id)).map((p) => p.id);
}

export const CHOICE_LABELS: Record<RowChoice, string> = {
  import: "Importa",
  clone: "Clona dopo l'import",
  later: "Completa più tardi",
  skip: "Salta",
  keep: "Tieni quello di questo PC",
  update: "Aggiorna con il file",
};

export const OUTCOME_LABELS: Record<TransferOutcome, string> = {
  found: "Cartella trovata",
  clone: "Da clonare",
  choose: "Da scegliere",
  existing: "Già su questo PC",
};

const counted = (count: number, one: string, many: string): string => `${count} ${count === 1 ? one : many}`;

/** Le righe del riepilogo con un conteggio diverso da zero. */
export function summaryLines(summary: TransferImportSummary): string[] {
  const lines: [number, string][] = [
    [summary.added, counted(summary.added, "workspace aggiunto", "workspace aggiunti")],
    [summary.updated, counted(summary.updated, "workspace aggiornato", "workspace aggiornati")],
    [summary.pending.length, counted(summary.pending.length, "workspace da completare", "workspace da completare")],
    [
      summary.kept,
      counted(summary.kept, "workspace già presente, lasciato com'era", "workspace già presenti, lasciati com'erano"),
    ],
    [summary.skipped, counted(summary.skipped, "workspace saltato", "workspace saltati")],
    [summary.skills, counted(summary.skills, "skill importata", "skill importate")],
  ];
  return lines.filter(([count]) => count > 0).map(([, text]) => text);
}
