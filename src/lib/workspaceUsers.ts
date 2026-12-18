// Utenti git di un workspace, ricavati dalle identità dei suoi repository: login GitHub (verificati) o, in
// mancanza, il `user.name` configurato. Testi e raggruppamenti, puri.

import type { GitIdentity } from "../bindings/GitIdentity.ts";
import type { GitIdentitySource } from "../bindings/GitIdentitySource.ts";

/** Un utente: un login GitHub o un'identità git non verificata. Con lo stesso nome restano due utenti diversi. */
export interface GitUser {
  name: string;
  /** Falso per un `user.name` che non corrisponde a un account GitHub noto. */
  verified: boolean;
}

/** Utenti per id di workspace; assente = non ancora letti, vuoto = nessun utente. */
export type UsersByWorkspace = Readonly<Record<string, readonly GitUser[]>>;

/** La root del workspace, in `GitIdentity.repo`. */
const ROOT_REPO = ".";

const SOURCE_TEXT: Record<GitIdentitySource, string> = {
  linked_account: "account scelto collegando il repository",
  github_user: "da github.user nella configurazione git",
  noreply_email: "dall'email noreply di GitHub configurata in git",
  gh_account: "user.name della configurazione git, uguale a un account di GitHub CLI",
  user_name: "user.name della configurazione git, non verificato come account GitHub",
};

/** Due utenti sono lo stesso senza badare alle maiuscole, come per i login di GitHub. */
export function sameUser(a: GitUser, b: GitUser): boolean {
  return userKey(a) === userKey(b);
}

export const includesUser = (users: readonly GitUser[], user: GitUser): boolean =>
  users.some((other) => sameUser(other, user));

/** `@login`, oppure il nome com'è: la chiocciola distingue a colpo d'occhio un login verificato. */
export const userLabel = (user: GitUser): string => (user.verified ? `@${user.name}` : user.name);

/** Chiave di un utente negli elenchi: un nome git può essere scritto come un login (`@nome`). */
export const userKey = (user: GitUser): string => `${user.verified ? "login" : "name"}:${user.name.toLowerCase()}`;

const userOf = (identity: GitIdentity): GitUser => ({
  name: identity.name,
  verified: identity.source !== "user_name",
});

/** Utenti senza doppioni, prima i login verificati; a parità resta l'ordine dato. */
function distinctUsers(users: readonly GitUser[]): GitUser[] {
  const distinct: GitUser[] = [];
  for (const user of users) if (!includesUser(distinct, user)) distinct.push(user);
  return distinct.sort((a, b) => Number(b.verified) - Number(a.verified));
}

/** Gli utenti di un workspace: uno solo, oppure diversi se i suoi repository hanno identità diverse. */
export const usersOfIdentities = (identities: readonly GitIdentity[]): GitUser[] =>
  distinctUsers(identities.map(userOf));

/** Gli utenti di tutti i workspace per il menu dei filtri: prima i login, poi le identità git, in ordine alfabetico. */
export function knownUsers(users: UsersByWorkspace): GitUser[] {
  const byName = Object.values(users)
    .flat()
    .sort((a, b) => a.name.localeCompare(b.name));
  return distinctUsers(byName);
}

/** Testo per la ricerca: i nomi come si vedono. */
export const usersSearchText = (users: readonly GitUser[] | undefined): string =>
  (users ?? []).map(userLabel).join(" ");

/**
 * Spiegazione per il tooltip, una riga per utente e provenienza: chi è, da dove viene e, se il workspace ha più
 * repository, in quali.
 */
export function usersTooltip(identities: readonly GitIdentity[]): string {
  return usersOfIdentities(identities)
    .flatMap((user) => {
      const own = identities.filter((identity) => sameUser(userOf(identity), user));
      const sources = [...new Set(own.map((identity) => identity.source))];
      return sources.map((source) => {
        const repos = own.filter((i) => i.source === source && i.repo !== ROOT_REPO).map((i) => i.repo);
        const kind = user.verified ? "Utente GitHub" : "Identità git";
        return `${kind} ${user.name}: ${SOURCE_TEXT[source]}${repos.length > 0 ? ` (${repos.join(", ")})` : ""}`;
      });
    })
    .join("\n");
}
