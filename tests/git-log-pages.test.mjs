import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  LOG_PAGE_SIZE,
  appendCommitPage,
  commitsMatching,
  formatCommitDate,
  hasMorePages,
} from "../src/lib/gitLogPages.ts";

const commit = (hash, subject = hash) => ({ hash, subject });

describe("gitLogPages: hasMorePages", () => {
  it("una pagina piena ne annuncia un'altra, una corta no", () => {
    assert.equal(hasMorePages(new Array(LOG_PAGE_SIZE).fill(0)), true);
    assert.equal(hasMorePages(new Array(LOG_PAGE_SIZE - 1).fill(0)), false);
    assert.equal(hasMorePages([]), false);
  });
});

describe("gitLogPages: appendCommitPage", () => {
  it("accoda in ordine", () => {
    const merged = appendCommitPage([commit("a"), commit("b")], [commit("c")]);
    assert.deepEqual(
      merged.map((c) => c.hash),
      ["a", "b", "c"],
    );
  });

  it("scarta i doppioni, tenendo il primo", () => {
    const first = commit("b", "gia' mostrato");
    const merged = appendCommitPage([commit("a"), first], [commit("b", "ripetuto"), commit("c")]);
    assert.deepEqual(
      merged.map((c) => c.hash),
      ["a", "b", "c"],
    );
    assert.equal(merged[1], first);
  });

  it("pagina vuota: stessa lista; l'input non cambia", () => {
    const loaded = [commit("a")];
    assert.deepEqual(appendCommitPage(loaded, []), loaded);
    appendCommitPage(loaded, [commit("z")]);
    assert.equal(loaded.length, 1);
  });
});

describe("gitLogPages: commitsMatching", () => {
  const list = [commit("1", "Fix: Crash all'avvio"), commit("2", "feat: grafo"), commit("3", "Più spazi  e àccenti")];

  it("cerca nel messaggio senza badare alle maiuscole", () => {
    assert.deepEqual(
      commitsMatching(list, "CRASH").map((c) => c.hash),
      ["1"],
    );
    assert.deepEqual(
      commitsMatching(list, "più").map((c) => c.hash),
      ["3"],
    );
  });

  it("gli spazi ai bordi non contano; vuota (anche solo spazi) = tutti", () => {
    assert.deepEqual(
      commitsMatching(list, "  grafo ").map((c) => c.hash),
      ["2"],
    );
    assert.equal(commitsMatching(list, "   ").length, 3);
    assert.equal(commitsMatching(list, "").length, 3);
  });

  it("nessuna corrispondenza: lista vuota; i caratteri speciali non sono una regex", () => {
    assert.deepEqual(commitsMatching(list, "zzz"), []);
    assert.deepEqual(commitsMatching(list, ".*"), []);
  });
});

describe("gitLogPages: formatCommitDate", () => {
  it("data e ora in italiano", () => {
    const text = formatCommitDate(Date.UTC(2023, 10, 14, 12, 0));
    assert.match(text, /2023/);
    assert.match(text, /nov/i);
  });

  it("un valore che non e' una data: vuota", () => {
    assert.equal(formatCommitDate(Number.NaN), "");
  });
});
