// Sotto-vista PR: filtri, testi degli stati vuoti e riassunto di check e
// review. Funzioni pure a zero dipendenze, testate con `node --test`.

import type { DeliveryMode } from "../bindings/DeliveryMode.ts";
import type { GitChecks } from "../bindings/GitChecks.ts";
import type { GitPullRequest } from "../bindings/GitPullRequest.ts";
import type { GitPullRequestFilter } from "../bindings/GitPullRequestFilter.ts";
import type { GitPullRequestsResult } from "../bindings/GitPullRequestsResult.ts";
import type { GitReviewDecision } from "../bindings/GitReviewDecision.ts";

export const PR_FILTERS: readonly { value: GitPullRequestFilter; label: string }[] = [
  { value: "open", label: "Aperte" },
  { value: "merged", label: "Unite" },
  { value: "closed", label: "Chiuse" },
  { value: "all", label: "Tutte" },
];

export const DEFAULT_PR_FILTER: GitPullRequestFilter = "open";

/** Messaggio di una condizione da risolvere o di una lista vuota. */
export interface PrNotice {
  title: string;
  detail?: string;
  /** Comando da eseguire, mostrato in monospazio. */
  command?: string;
}

/** Avviso per le risposte di `gh` che non sono un elenco (assente, non autenticato, nessun remote GitHub). */
export function unavailableNotice(result: Exclude<GitPullRequestsResult, { status: "ok" }>): PrNotice {
  switch (result.status) {
    case "gh_missing":
      return {
        title: "GitHub CLI non trovato",
        detail: "Installa gh e riapri l'app per vedere la storia delle pull request.",
      };
    case "gh_not_authenticated":
      return { title: "GitHub CLI non autenticato", detail: "Esegui in un terminale:", command: "gh auth login" };
    case "no_github_remote":
      return {
        title: "Nessun remote GitHub",
        detail: "Il repository non ha un remote su GitHub: non ci sono pull request da mostrare.",
      };
  }
}

const EMPTY_TITLE: Record<GitPullRequestFilter, string> = {
  open: "Nessuna pull request aperta",
  merged: "Nessuna pull request unita",
  closed: "Nessuna pull request chiusa",
  all: "Nessuna pull request",
};

/** Lista vuota: se il workspace consegna in `local_merge` il motivo e' che non apre pull request. */
export function emptyNotice(filter: GitPullRequestFilter, delivery: DeliveryMode | undefined): PrNotice {
  const title = EMPTY_TITLE[filter];
  if (delivery === "local_merge") {
    return {
      title,
      detail: "Questo workspace consegna con unione locale (local_merge): i task non aprono pull request.",
    };
  }
  return { title };
}

/** Quando e' successo l'ultimo fatto della PR: unione, chiusura o, se ancora aperta, apertura. */
export function settledAt(pr: Pick<GitPullRequest, "merged_at" | "closed_at" | "created_at">): number {
  return pr.merged_at ?? pr.closed_at ?? pr.created_at;
}

/** Le aperte (card) e le altre (righe compatte, dalla piu' recente). */
export function splitPullRequests(prs: readonly GitPullRequest[]): {
  open: GitPullRequest[];
  others: GitPullRequest[];
} {
  return {
    open: prs.filter((p) => p.state === "open"),
    others: prs.filter((p) => p.state !== "open").sort((a, b) => settledAt(b) - settledAt(a)),
  };
}

export type ChecksTone = "ok" | "fail" | "pending";

export interface ChecksSummary {
  text: string;
  tone: ChecksTone;
}

/** "check 6/6" con il suo tono; `null` se la PR non ha controlli. Un fallito pesa piu' di un in corso. */
export function checksSummary(checks: GitChecks): ChecksSummary | null {
  if (checks.total <= 0) return null;
  const text = `check ${checks.passed}/${checks.total}`;
  if (checks.failed > 0) return { text, tone: "fail" };
  if (checks.pending > 0) return { text, tone: "pending" };
  return { text, tone: "ok" };
}

const REVIEW_LABELS: Record<GitReviewDecision, string | null> = {
  approved: "approvata",
  changes_requested: "modifiche richieste",
  review_required: "review richiesta",
  none: null,
};

/** Testo della decisione di review; `null` se nessuna. */
export const reviewLabel = (review: GitReviewDecision): string | null => REVIEW_LABELS[review];

const HTTP_URL = /^https?:\/\//;
const PULL_NUMBER = /\/pull\/(\d+)(?:[/?#]|$)/;

/** L'indirizzo, se e' http(s): l'unico che si apre nel browser. */
export const openablePrUrl = (url: string): string | null => (HTTP_URL.test(url) ? url : null);

/** "PR #43" dall'indirizzo di una pull request GitHub; "PR" se il numero non si legge. */
export function pullRequestLabel(url: string): string {
  const match = PULL_NUMBER.exec(url);
  return match ? `PR #${match[1]}` : "PR";
}
