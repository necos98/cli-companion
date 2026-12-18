// Collegamento di una cartella a un repository remoto: la bozza del modulo, la richiesta che ne esce e i testi.
// Pura, testata da tests/git-link.test.mjs. La validazione che conta è nel backend (src-tauri/src/git/link).

import type { GhAccountList } from "../bindings/GhAccountList.ts";
import type { GitAddressCheck } from "../bindings/GitAddressCheck.ts";
import type { GitFolder } from "../bindings/GitFolder.ts";
import type { GitHubRepository } from "../bindings/GitHubRepository.ts";
import type { GitLinkNotice } from "../bindings/GitLinkNotice.ts";
import type { GitLinkRequest } from "../bindings/GitLinkRequest.ts";
import type { GitLinkTarget } from "../bindings/GitLinkTarget.ts";
import type { GitRepoLink } from "../bindings/GitRepoLink.ts";
import { chooseLocation } from "./workspaceLocation.ts";
import type { LocationFields } from "./workspaceLocation.ts";
import { matchesWords, searchWords } from "./textSearch.ts";

/** Come si indica il repository: un indirizzo scritto, uno dei propri su GitHub, uno da creare. */
export type LinkMode = "address" | "pick" | "create";

export interface LinkDraft {
  mode: LinkMode;
  address: string;
  /** Account per l'indirizzo scritto; `null` = le credenziali di Git. */
  addressAccount: string | null;
  /** L'account l'ha scelto l'utente: non lo cambia più la proposta. */
  accountChosen: boolean;
  /** Indirizzo per cui si è già cercato l'account. */
  checkedAddress: string | null;
  /** Perché non si è potuto proporre un account per quell'indirizzo. */
  accountProblem: string | null;
  /** Account di GitHub con cui si sceglie o si crea; `null` = il primo dell'elenco. */
  account: string | null;
  picked: GitHubRepository | null;
  /** `null` = l'account stesso. */
  owner: string | null;
  name: string;
  private: boolean;
  /** Il cambio di `origin` confermato, come `replacementKey`. */
  confirmed: string | null;
}

export type LinkChoice = { ok: true; request: GitLinkRequest } | { ok: false; error: string };

/** Nome valido per GitHub ricavato da quello della cartella; vuoto se non ne resta nulla. */
export function suggestedRepoName(folder: string): string {
  return folder
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^A-Za-z0-9._-]+/g, "-")
    .replace(/^[-.]+|[-.]+$/g, "")
    .replace(/\.git$/i, "");
}

export function newLinkDraft(folderName: string): LinkDraft {
  return {
    mode: "address",
    address: "",
    addressAccount: null,
    accountChosen: false,
    checkedAddress: null,
    accountProblem: null,
    account: null,
    picked: null,
    owner: null,
    name: suggestedRepoName(folderName),
    private: true,
    confirmed: null,
  };
}

/** Un indirizzo nuovo riparte senza account: quello di prima era per un altro repository. */
export function withAddress(draft: LinkDraft, address: string): LinkDraft {
  return { ...draft, address, addressAccount: null, accountChosen: false, checkedAddress: null, accountProblem: null };
}

/** L'esito della verifica di `address`, scartato se nel frattempo l'indirizzo è cambiato. */
export function withAddressCheck(draft: LinkDraft, address: string, check: GitAddressCheck): LinkDraft {
  if (draft.address.trim() !== address) return draft;
  const addressAccount = draft.accountChosen ? draft.addressAccount : check.account;
  return { ...draft, checkedAddress: address, addressAccount, accountProblem: check.account_problem };
}

/** Cambiare account cambia i repository e i proprietari fra cui scegliere. */
export function withAccount(draft: LinkDraft, account: string): LinkDraft {
  return { ...draft, account, picked: null, owner: null };
}

/** L'indirizzo scritto va ancora verificato per trovarne l'account. */
export const needsAddressCheck = (draft: LinkDraft): boolean =>
  draft.mode === "address" && draft.address.trim() !== "" && draft.checkedAddress !== draft.address.trim();

function targetOf(draft: LinkDraft): GitLinkTarget | string {
  switch (draft.mode) {
    case "address": {
      const address = draft.address.trim();
      return address === ""
        ? "Scrivi l'indirizzo del repository."
        : { kind: "existing", address, account: draft.addressAccount };
    }
    case "pick":
      return draft.picked && draft.account
        ? { kind: "existing", address: draft.picked.address, account: draft.account }
        : "Scegli un repository dall'elenco.";
    case "create": {
      const name = draft.name.trim();
      if (!draft.account) return "Scegli l'account con cui creare il repository.";
      if (name === "") return "Scrivi il nome del nuovo repository.";
      return {
        kind: "create",
        account: draft.account,
        owner: draft.owner ?? draft.account,
        name,
        private: draft.private,
      };
    }
  }
}

const addressOf = (target: GitLinkTarget): string =>
  target.kind === "existing" ? target.address : `https://github.com/${target.owner}/${target.name}.git`;

/** Il cambio di `origin` che la bozza comporta; `null` se non sostituisce nulla. */
export function replacement(draft: LinkDraft, origin: string | null): { from: string; to: string } | null {
  const target = targetOf(draft);
  if (origin === null || typeof target === "string") return null;
  const to = addressOf(target);
  return to === origin ? null : { from: origin, to };
}

/** Identifica un cambio: la conferma di uno non vale per un altro. */
export const replacementKey = (change: { from: string; to: string }): string =>
  JSON.stringify([change.from, change.to]);

/** La richiesta da inviare, o che cosa manca. `origin`: l'indirizzo attuale del repository. */
export function linkRequest(draft: LinkDraft, origin: string | null): LinkChoice {
  const target = targetOf(draft);
  if (typeof target === "string") return { ok: false, error: target };
  const change = replacement(draft, origin);
  if (change !== null && draft.confirmed !== replacementKey(change)) {
    return { ok: false, error: "Conferma il cambio di repository." };
  }
  return { ok: true, request: { target, replace: change?.from ?? null } };
}

/**
 * La cartella da leggere, o `null` finché i campi non la indicano. Un percorso WSL conta solo in forma Linux: gli
 * altri si convertono all'uscita dal campo.
 */
export function folderOf(fields: LocationFields): GitFolder | null {
  const choice = chooseLocation(fields);
  if (!choice.ok || (choice.location.kind === "wsl" && !choice.location.path.startsWith("/"))) return null;
  return choice.location;
}

/** A che punto è il collegamento di un repository, in una riga. */
export function linkSummary(link: GitRepoLink): string {
  if (!link.git) return "Questa cartella non ha Git.";
  if (link.origin !== null) return link.origin;
  return link.locked === null ? "Repository senza origin: non è collegato a nessun indirizzo." : "Repository";
}

/** Che cosa manca per usare GitHub CLI; `null` se ci sono degli account. */
export function accountsProblem(accounts: GhAccountList): string | null {
  switch (accounts.status) {
    case "ok":
      return null;
    case "gh_missing":
      return "GitHub CLI (gh) non è installato in questo ambiente: installalo per scegliere o creare un repository. L'indirizzo scritto a mano funziona lo stesso.";
    case "gh_outdated":
      return "GitHub CLI (gh) è troppo vecchio: aggiornalo per scegliere o creare un repository. L'indirizzo scritto a mano funziona lo stesso.";
    case "gh_not_authenticated":
      return "GitHub CLI non è autenticato: esegui gh auth login per scegliere o creare un repository. L'indirizzo scritto a mano funziona lo stesso.";
  }
}

const NOTICE_TEXT: Record<GitLinkNotice, string> = {
  history_adopted: "I tuoi file sono rimasti com'erano: le differenze con il repository si vedono come modifiche.",
  separate_history:
    "Il repository remoto ha una storia diversa dalla tua, che non è stata unita: prima di un push serve unirle a mano.",
  fetch_failed: "La storia remota non è stata scaricata: aggiornala con git fetch.",
  read_only_account: "L'account scelto può leggere il repository ma non fare push.",
  already_created: "Il repository esisteva già, vuoto: è stato usato quello.",
};

/** Avvisi che chiedono attenzione, non semplici conferme. */
const WARNINGS: ReadonlySet<GitLinkNotice> = new Set(["separate_history", "fetch_failed", "read_only_account"]);

/** Esito di un collegamento riuscito, per l'avviso. */
export function linkedText(origin: string, notices: readonly GitLinkNotice[]): string {
  return [`Cartella collegata a ${origin}.`, ...notices.map((n) => NOTICE_TEXT[n])].join(" ");
}

export const isWarning = (notices: readonly GitLinkNotice[]): boolean => notices.some((n) => WARNINGS.has(n));

/** I repository che contengono tutte le parole cercate. */
export function filterRepositories(list: readonly GitHubRepository[], query: string): readonly GitHubRepository[] {
  const words = searchWords(query);
  return words.length === 0 ? list : list.filter((r) => matchesWords(r.full_name, words));
}
