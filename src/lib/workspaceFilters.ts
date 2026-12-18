// Filtri dell'elenco dei workspace (menu accanto alla ricerca, in sidebar e Home), da combinare con il testo
// cercato. Puri. Un filtro nuovo è un campo di `WorkspaceFilters` e una condizione in `shownWorkspaces`.

import { activityState, NO_ACTIVITY } from "./workspaceActivity.ts";
import type { ActivitySignals } from "./workspaceActivity.ts";
import { filterWorkspaces } from "./workspaceSearch.ts";
import { includesUser, sameUser, userKey, userLabel, usersSearchText } from "./workspaceUsers.ts";
import type { GitUser, UsersByWorkspace } from "./workspaceUsers.ts";

export interface WorkspaceFilters {
  /** Solo i workspace con un pallino di attività, qualunque sia. */
  active: boolean;
  /** Solo i workspace di almeno uno di questi utenti (o senza utente, con `noUser`). */
  users: readonly GitUser[];
  /** Solo i workspace senza utente (o di uno degli `users`). */
  noUser: boolean;
}

export const NO_FILTERS: WorkspaceFilters = { active: false, users: [], noUser: false };

/** Nome del filtro per attività, nel menu e nell'etichetta che lo toglie. */
export const ACTIVE_FILTER_LABEL = "Al lavoro o finiti da poco";

/** Nome del filtro dei workspace senza utente, nel menu e nell'etichetta che lo toglie. */
export const NO_USER_FILTER_LABEL = "Senza utente";

/** Ciò che i filtri guardano oltre al workspace. */
export interface FilterData {
  signals: ActivitySignals;
  users: UsersByWorkspace;
  now: number;
}

/** Aggiunge l'utente al filtro o, se c'è già, lo toglie. */
export function toggleUser(filters: WorkspaceFilters, user: GitUser): WorkspaceFilters {
  const users = includesUser(filters.users, user)
    ? filters.users.filter((other) => !sameUser(other, user))
    : [...filters.users, user];
  return { ...filters, users };
}

/** Un filtro acceso: come si chiama e i filtri senza di lui. */
export interface ActiveFilter {
  key: string;
  label: string;
  without: WorkspaceFilters;
}

/** I filtri accesi, nell'ordine del menu. */
export function activeFilters(filters: WorkspaceFilters): ActiveFilter[] {
  const list: ActiveFilter[] = [];
  if (filters.active) list.push({ key: "active", label: ACTIVE_FILTER_LABEL, without: { ...filters, active: false } });
  for (const user of filters.users)
    list.push({ key: userKey(user), label: userLabel(user), without: toggleUser(filters, user) });
  if (filters.noUser)
    list.push({ key: "no-user", label: NO_USER_FILTER_LABEL, without: { ...filters, noUser: false } });
  return list;
}

const filtersByUser = (filters: WorkspaceFilters): boolean => filters.users.length > 0 || filters.noUser;

/** Un workspace di cui non si è ancora letto l'utente (`undefined`) non corrisponde a nessuna scelta. */
function matchesUsers(users: readonly GitUser[] | undefined, filters: WorkspaceFilters): boolean {
  if (users === undefined) return false;
  return users.length === 0 ? filters.noUser : users.some((user) => includesUser(filters.users, user));
}

/**
 * Workspace che passano ricerca e filtri, nell'ordine scelto dall'utente. Senza testo né filtri: lo stesso
 * elenco (stesso riferimento).
 */
export function shownWorkspaces<T extends { id: string; name: string; path: string; group?: string }>(
  workspaces: readonly T[],
  query: string,
  filters: WorkspaceFilters,
  { signals, users, now }: FilterData,
): readonly T[] {
  let shown = filterWorkspaces(workspaces, query, (ws) => `${usersSearchText(users[ws.id])} ${ws.group ?? ""}`);
  if (filters.active) shown = shown.filter((ws) => activityState(signals[ws.id] ?? NO_ACTIVITY, now) !== null);
  if (filtersByUser(filters)) shown = shown.filter((ws) => matchesUsers(users[ws.id], filters));
  return shown;
}

/** Ricerca o filtri attivi: l'elenco può essere più corto di quello completo. */
export const isNarrowed = (query: string, filters: WorkspaceFilters): boolean =>
  query.trim() !== "" || activeFilters(filters).length > 0;

/** Perché un gruppo della sidebar non si chiude mentre l'elenco è ristretto (`isNarrowed`). */
export const GROUPS_HELD_OPEN_HINT = "Con ricerca o filtri attivi i gruppi restano aperti";

/** Gli utenti scelti nel filtro che nessun workspace ha più (identità cambiata, workspace rimosso). */
export const missingUsers = (filters: WorkspaceFilters, known: readonly GitUser[]): GitUser[] =>
  filters.users.filter((user) => !includesUser(known, user));

/**
 * Messaggio dell'elenco quando ricerca e filtri non lasciano nulla: quali condizioni lo svuotano e, se un utente
 * scelto non c'è più, che il filtro va tolto. `known`: gli utenti di tutti i workspace.
 */
export function noShownWorkspace(query: string, filters: WorkspaceFilters, known: readonly GitUser[]): string {
  const owners = [
    ...(filters.users.length > 0 ? [`di ${filters.users.map(userLabel).join(" o ")}`] : []),
    ...(filters.noUser ? ["senza utente"] : []),
  ].join(" o ");
  const text = query.trim();
  const parts = [
    "Nessun workspace",
    filters.active ? "al lavoro o finito da poco" : "",
    owners,
    text ? `per “${text}”` : "",
  ];
  const message = `${parts.filter(Boolean).join(" ")}.`;
  const missing = missingUsers(filters, known).map(userLabel);
  if (missing.length === 0) return message;
  const gone = missing.length === 1 ? "non compare più" : "non compaiono più";
  return `${message} ${missing.join(" e ")} ${gone} in nessun workspace: togli il filtro per rivedere gli altri.`;
}
