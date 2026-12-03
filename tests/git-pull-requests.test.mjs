import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_PR_FILTER,
  PR_FILTERS,
  checksSummary,
  emptyNotice,
  openablePrUrl,
  pullRequestLabel,
  reviewLabel,
  settledAt,
  splitPullRequests,
  unavailableNotice,
} from "../src/lib/gitPullRequests.ts";

const pr = (number, state, extra = {}) => ({
  number,
  state,
  created_at: number * 10,
  merged_at: null,
  closed_at: null,
  ...extra,
});

describe("gitPullRequests: filtri", () => {
  it("quattro filtri, di default le aperte", () => {
    assert.deepEqual(
      PR_FILTERS.map((f) => f.value),
      ["open", "merged", "closed", "all"],
    );
    assert.equal(DEFAULT_PR_FILTER, "open");
  });
});

describe("gitPullRequests: avvisi", () => {
  it("gh mancante, non autenticato e senza remote GitHub", () => {
    assert.match(unavailableNotice({ status: "gh_missing" }).title, /non trovato/);
    assert.equal(unavailableNotice({ status: "gh_not_authenticated" }).command, "gh auth login");
    assert.match(unavailableNotice({ status: "no_github_remote" }).title, /remote GitHub/);
  });

  it("lista vuota: un titolo per filtro e la spiegazione in local_merge", () => {
    assert.equal(emptyNotice("open", "pr").title, "Nessuna pull request aperta");
    assert.equal(emptyNotice("merged", undefined).title, "Nessuna pull request unita");
    assert.equal(emptyNotice("closed", "push").title, "Nessuna pull request chiusa");
    assert.equal(emptyNotice("all", "pr").detail, undefined);
    assert.match(emptyNotice("all", "local_merge").detail, /local_merge/);
  });
});

describe("gitPullRequests: elenco", () => {
  it("separa le aperte dalle altre, le altre dalla piu' recente; l'input non cambia", () => {
    const list = [
      pr(1, "merged", { merged_at: 100 }),
      pr(2, "open"),
      pr(3, "closed", { closed_at: 300 }),
      pr(4, "merged", { merged_at: 200 }),
    ];
    const { open, others } = splitPullRequests(list);
    assert.deepEqual(
      open.map((p) => p.number),
      [2],
    );
    assert.deepEqual(
      others.map((p) => p.number),
      [3, 4, 1],
    );
    assert.equal(list[0].number, 1);
  });

  it("settledAt: unione, chiusura, poi apertura", () => {
    assert.equal(settledAt(pr(1, "merged", { merged_at: 5, closed_at: 6 })), 5);
    assert.equal(settledAt(pr(1, "closed", { closed_at: 6 })), 6);
    assert.equal(settledAt(pr(1, "open")), 10);
  });
});

describe("gitPullRequests: check e review", () => {
  it("check: ok, in corso, falliti; nessun controllo = niente", () => {
    assert.deepEqual(checksSummary({ passed: 6, failed: 0, pending: 0, total: 6 }), { text: "check 6/6", tone: "ok" });
    assert.equal(checksSummary({ passed: 4, failed: 0, pending: 2, total: 6 }).tone, "pending");
    assert.equal(checksSummary({ passed: 4, failed: 1, pending: 1, total: 6 }).tone, "fail");
    assert.equal(checksSummary({ passed: 0, failed: 0, pending: 0, total: 0 }), null);
  });

  it("review: testo per ogni decisione, nessuna = niente", () => {
    assert.equal(reviewLabel("approved"), "approvata");
    assert.equal(reviewLabel("changes_requested"), "modifiche richieste");
    assert.equal(reviewLabel("review_required"), "review richiesta");
    assert.equal(reviewLabel("none"), null);
  });
});

describe("gitPullRequests: indirizzi", () => {
  it("si apre solo http(s)", () => {
    assert.equal(openablePrUrl("https://github.com/o/r/pull/3"), "https://github.com/o/r/pull/3");
    assert.equal(openablePrUrl("http://example.com"), "http://example.com");
    assert.equal(openablePrUrl("javascript:alert(1)"), null);
    assert.equal(openablePrUrl("file:///etc/passwd"), null);
    assert.equal(openablePrUrl(""), null);
  });

  it("etichetta dal numero nell'indirizzo", () => {
    assert.equal(pullRequestLabel("https://github.com/o/r/pull/43"), "PR #43");
    assert.equal(pullRequestLabel("https://github.com/o/r/pull/43/files"), "PR #43");
    assert.equal(pullRequestLabel("https://github.com/o/r/pull/43?x=1"), "PR #43");
    assert.equal(pullRequestLabel("https://github.com/o/r"), "PR");
    assert.equal(pullRequestLabel("https://github.com/o/r/pull/abc"), "PR");
  });
});
