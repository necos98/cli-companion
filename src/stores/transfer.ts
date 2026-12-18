// Trasferimento della configurazione: export preparato, import aperto, workspace da completare e loro cloni. Sta qui e
// non nella pagina perché un clone continua anche con le Impostazioni chiuse. Funzioni pure + archivio.

import { createStore } from "../lib/store.ts";
import { newDraft } from "../lib/transfer.ts";
import type { ImportDraft } from "../lib/transfer.ts";
import type { TransferCloneProgress } from "../bindings/TransferCloneProgress.ts";
import type { TransferExportPreview } from "../bindings/TransferExportPreview.ts";
import type { TransferImportPreview } from "../bindings/TransferImportPreview.ts";
import type { TransferImportSummary } from "../bindings/TransferImportSummary.ts";
import type { TransferPending } from "../bindings/TransferPending.ts";
import type { TransferPlannedWorkspace } from "../bindings/TransferPlannedWorkspace.ts";

/** L'operazione in corso nella pagina: una alla volta. */
export type TransferBusy = "prepare" | "save" | "open" | "apply";

export interface OpenImport {
  preview: TransferImportPreview;
  draft: ImportDraft;
  /** L'ultimo piano calcolato; `null` finché non arriva il primo. */
  plan: readonly TransferPlannedWorkspace[] | null;
  /** Il piano non segue ancora le ultime scelte. */
  planning: boolean;
  /** Perché le ultime scelte non valgono. */
  planError: string | null;
}

export type CloneState =
  | { phase: "queued" }
  /** `progress`: `null` finché il backend non manda il primo avanzamento. */
  | { phase: "running"; progress: TransferCloneProgress | null }
  | { phase: "failed"; error: string };

export interface TransferState {
  busy: TransferBusy | null;
  /** L'ultima operazione della pagina non è riuscita. */
  error: string | null;
  exported: TransferExportPreview | null;
  /** Dove si è salvato l'ultimo export. */
  savedPath: string | null;
  opened: OpenImport | null;
  summary: TransferImportSummary | null;
  /** `null` finché non si è letto dal backend. */
  pending: readonly TransferPending[] | null;
  pendingError: string | null;
  /** Cloni in attesa, in corso o falliti, per id del workspace da completare. */
  clones: Readonly<Record<string, CloneState>>;
}

export const INITIAL_TRANSFER: TransferState = {
  busy: null,
  error: null,
  exported: null,
  savedPath: null,
  opened: null,
  summary: null,
  pending: null,
  pendingError: null,
  clones: {},
};

export function started(s: TransferState, busy: TransferBusy): TransferState {
  return { ...s, busy, error: null };
}

/** L'operazione è finita, con un errore o senza. */
export function ended(s: TransferState, error: string | null): TransferState {
  return { ...s, busy: null, error };
}

/** Un export pronto prende il posto di ciò che la pagina mostrava. */
export function exportPrepared(s: TransferState, exported: TransferExportPreview): TransferState {
  return { ...s, exported, savedPath: null, opened: null, summary: null };
}

export function exportSaved(s: TransferState, savedPath: string): TransferState {
  return { ...s, exported: null, savedPath };
}

export function importOpened(s: TransferState, preview: TransferImportPreview): TransferState {
  const opened = { preview, draft: newDraft(preview.replace), plan: null, planning: true, planError: null };
  return { ...s, opened, exported: null, savedPath: null, summary: null };
}

const changeOpened = (s: TransferState, change: (opened: OpenImport) => OpenImport): TransferState =>
  s.opened ? { ...s, opened: change(s.opened) } : s;

/** Una scelta cambiata: il piano mostrato resta, ma va ricalcolato. */
export function draftChanged(s: TransferState, change: (draft: ImportDraft) => ImportDraft): TransferState {
  return changeOpened(s, (o) => ({ ...o, draft: change(o.draft), planning: true }));
}

/** Il piano delle scelte `draft`: se nel frattempo sono cambiate non vale più. */
export function planned(
  s: TransferState,
  draft: ImportDraft,
  plan: readonly TransferPlannedWorkspace[],
): TransferState {
  return changeOpened(s, (o) => (o.draft === draft ? { ...o, plan, planning: false, planError: null } : o));
}

export function planFailed(s: TransferState, draft: ImportDraft, planError: string): TransferState {
  return changeOpened(s, (o) => (o.draft === draft ? { ...o, planning: false, planError } : o));
}

export function imported(s: TransferState, summary: TransferImportSummary): TransferState {
  return { ...s, opened: null, summary };
}

/** Chiude l'anteprima o il riepilogo mostrato. */
export function closed(s: TransferState): TransferState {
  return { ...s, error: null, exported: null, savedPath: null, opened: null, summary: null };
}

export function pendingLoaded(s: TransferState, pending: readonly TransferPending[]): TransferState {
  return { ...s, pending, pendingError: null };
}

export function pendingFailed(s: TransferState, pendingError: string): TransferState {
  return { ...s, pendingError };
}

export function cloneChanged(s: TransferState, id: string, clone: CloneState | null): TransferState {
  if (clone !== null) return { ...s, clones: { ...s.clones, [id]: clone } };
  return { ...s, clones: Object.fromEntries(Object.entries(s.clones).filter(([other]) => other !== id)) };
}

/** Un avanzamento arrivato dopo la fine non riapre il clone. */
export function cloneAdvanced(s: TransferState, id: string, progress: TransferCloneProgress): TransferState {
  return s.clones[id]?.phase === "running" ? cloneChanged(s, id, { phase: "running", progress }) : s;
}

/** Il prossimo clone in attesa, nell'ordine in cui sono stati chiesti; `null` se uno è già in corso. */
export function nextClone(s: TransferState): string | null {
  const clones = Object.entries(s.clones);
  if (clones.some(([, clone]) => clone.phase === "running")) return null;
  return clones.find(([, clone]) => clone.phase === "queued")?.[0] ?? null;
}

export function createTransferStore() {
  const store = createStore<TransferState>(INITIAL_TRANSFER);
  return {
    ...store,
    started: (busy: TransferBusy) => store.update((s) => started(s, busy)),
    ended: (error: string | null) => store.update((s) => ended(s, error)),
    exportPrepared: (preview: TransferExportPreview) => store.update((s) => exportPrepared(s, preview)),
    exportSaved: (path: string) => store.update((s) => exportSaved(s, path)),
    importOpened: (preview: TransferImportPreview) => store.update((s) => importOpened(s, preview)),
    draftChanged: (change: (draft: ImportDraft) => ImportDraft) => store.update((s) => draftChanged(s, change)),
    planned: (draft: ImportDraft, plan: readonly TransferPlannedWorkspace[]) =>
      store.update((s) => planned(s, draft, plan)),
    planFailed: (draft: ImportDraft, error: string) => store.update((s) => planFailed(s, draft, error)),
    imported: (summary: TransferImportSummary) => store.update((s) => imported(s, summary)),
    closed: () => store.update(closed),
    pendingLoaded: (pending: readonly TransferPending[]) => store.update((s) => pendingLoaded(s, pending)),
    pendingFailed: (error: string) => store.update((s) => pendingFailed(s, error)),
    cloneChanged: (id: string, clone: CloneState | null) => store.update((s) => cloneChanged(s, id, clone)),
    cloneAdvanced: (id: string, progress: TransferCloneProgress) => store.update((s) => cloneAdvanced(s, id, progress)),
  };
}

export const transferStore = createTransferStore();
