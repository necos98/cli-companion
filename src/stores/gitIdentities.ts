// Identità git dei workspace visibili (l'utente con cui si lavora in ciascuno), lette da sidebar, Home e
// intestazione del workspace. Le aggiorna `app/gitIdentities.ts`.

import { createStore } from "../lib/store.ts";
import { usersOfIdentities } from "../lib/workspaceUsers.ts";
import type { GitUser, UsersByWorkspace } from "../lib/workspaceUsers.ts";
import type { GitIdentity } from "../bindings/GitIdentity.ts";

export interface GitIdentitiesState {
  /** Identità per id di workspace; assente = non ancora lette, vuoto = nessun utente. */
  identities: Readonly<Record<string, readonly GitIdentity[]>>;
  /** Gli stessi workspace, con gli utenti senza doppioni. */
  users: UsersByWorkspace;
}

export const INITIAL_GIT_IDENTITIES: GitIdentitiesState = { identities: {}, users: {} };

const sameIdentities = (a: readonly GitIdentity[], b: readonly GitIdentity[]): boolean =>
  a.length === b.length && a.every((x, i) => x.repo === b[i].repo && x.name === b[i].name && x.source === b[i].source);

/** Memorizza le identità di un workspace; uguali a quelle note: stesso stato (nessun ridisegno). */
export function setIdentities(
  s: GitIdentitiesState,
  id: string,
  identities: readonly GitIdentity[],
): GitIdentitiesState {
  const current = s.identities[id];
  if (current !== undefined && sameIdentities(current, identities)) return s;
  return {
    identities: { ...s.identities, [id]: identities },
    users: { ...s.users, [id]: usersOfIdentities(identities) },
  };
}

/** Toglie i workspace per cui `keep` è falso. Niente da togliere: stesso stato. */
export function retain(s: GitIdentitiesState, keep: (id: string) => boolean): GitIdentitiesState {
  if (Object.keys(s.identities).every(keep)) return s;
  const only = <T>(record: Readonly<Record<string, T>>): Record<string, T> =>
    Object.fromEntries(Object.entries(record).filter(([id]) => keep(id)));
  return { identities: only(s.identities), users: only(s.users) };
}

// Selettori: il valore restituito è stabile finché il dato non cambia.

const NO_IDENTITIES: readonly GitIdentity[] = [];
const NO_USERS: readonly GitUser[] = [];

export const identitiesOf = (s: GitIdentitiesState, id: string): readonly GitIdentity[] =>
  s.identities[id] ?? NO_IDENTITIES;

export const usersOf = (s: GitIdentitiesState, id: string): readonly GitUser[] => s.users[id] ?? NO_USERS;

export const usersByWorkspace = (s: GitIdentitiesState): UsersByWorkspace => s.users;

export function createGitIdentitiesStore() {
  const store = createStore<GitIdentitiesState>(INITIAL_GIT_IDENTITIES);
  return {
    ...store,
    setIdentities: (id: string, identities: readonly GitIdentity[]) =>
      store.update((s) => setIdentities(s, id, identities)),
    retain: (keep: (id: string) => boolean) => store.update((s) => retain(s, keep)),
  };
}

export const gitIdentitiesStore = createGitIdentitiesStore();
