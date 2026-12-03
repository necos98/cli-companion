// Stato Git dei workspace visibili nella sidebar: sintesi del checkout
// principale (repo ".") e numero di pull request aperte. Letto dalla sidebar e
// dalle intestazioni dei pannelli, e riusato dalla tab Git del pannello Task.

import { createStore } from "../lib/store.ts";
import type { GitStatusSummary } from "../bindings/GitStatusSummary.ts";

export interface GitState {
  /** Sintesi del checkout principale; assente = non ancora letta. */
  status: Readonly<Record<string, GitStatusSummary>>;
  /** Pull request aperte; `null` = non disponibili (gh assente o non autenticato, nessun remote GitHub). */
  openPrs: Readonly<Record<string, number | null>>;
}

export const INITIAL_GIT: GitState = { status: {}, openPrs: {} };

const has = (record: object, key: string): boolean => Object.prototype.hasOwnProperty.call(record, key);

export function sameStatus(a: GitStatusSummary, b: GitStatusSummary): boolean {
  return (
    a.is_repo === b.is_repo &&
    a.branch === b.branch &&
    a.detached === b.detached &&
    a.head === b.head &&
    a.upstream === b.upstream &&
    a.ahead === b.ahead &&
    a.behind === b.behind &&
    a.changed === b.changed
  );
}

/** Memorizza la sintesi; una uguale a quella nota non cambia lo stato (nessun ridisegno). */
export function setStatus(s: GitState, id: string, status: GitStatusSummary): GitState {
  const current = s.status[id];
  return current !== undefined && sameStatus(current, status) ? s : { ...s, status: { ...s.status, [id]: status } };
}

export function setOpenPrs(s: GitState, id: string, count: number | null): GitState {
  return has(s.openPrs, id) && s.openPrs[id] === count ? s : { ...s, openPrs: { ...s.openPrs, [id]: count } };
}

function keepOnly<T>(record: Readonly<Record<string, T>>, keep: ReadonlySet<string>): Readonly<Record<string, T>> {
  return Object.keys(record).every((id) => keep.has(id))
    ? record
    : Object.fromEntries(Object.entries(record).filter(([id]) => keep.has(id)));
}

/** Toglie i workspace che non sono tra `keep` (rimossi o archiviati). Niente da togliere: stesso stato. */
export function retain(s: GitState, keep: ReadonlySet<string>): GitState {
  const status = keepOnly(s.status, keep);
  const openPrs = keepOnly(s.openPrs, keep);
  return status === s.status && openPrs === s.openPrs ? s : { status, openPrs };
}

// Selettori: il valore restituito è stabile finché il dato non cambia.

export const gitStatusOf = (s: GitState, id: string): GitStatusSummary | undefined => s.status[id];

/** Pull request aperte del workspace; `null` = non disponibili o non ancora lette. */
export const openPullRequestsOf = (s: GitState, id: string): number | null => s.openPrs[id] ?? null;

export function createGitStore() {
  const store = createStore<GitState>(INITIAL_GIT);
  return {
    ...store,
    setStatus: (id: string, status: GitStatusSummary) => store.update((s) => setStatus(s, id, status)),
    setOpenPrs: (id: string, count: number | null) => store.update((s) => setOpenPrs(s, id, count)),
    retain: (keep: ReadonlySet<string>) => store.update((s) => retain(s, keep)),
  };
}

export const gitStore = createGitStore();
