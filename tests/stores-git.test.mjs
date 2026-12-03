import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  INITIAL_GIT,
  createGitStore,
  gitStatusOf,
  openPullRequestsOf,
  retain,
  setOpenPrs,
  setStatus,
} from "../src/stores/git.ts";

const status = (extra = {}) => ({
  is_repo: true,
  branch: "main",
  detached: false,
  head: "abc1234",
  upstream: null,
  ahead: 0,
  behind: 0,
  changed: 0,
  ...extra,
});

describe("stores/git: transizioni", () => {
  it("setStatus memorizza e legge per workspace", () => {
    const s = setStatus(INITIAL_GIT, "a", status());
    assert.equal(gitStatusOf(s, "a").branch, "main");
    assert.equal(gitStatusOf(s, "b"), undefined);
  });

  it("setStatus con una sintesi uguale non cambia lo stato (e mantiene il riferimento)", () => {
    const s = setStatus(INITIAL_GIT, "a", status());
    assert.equal(setStatus(s, "a", status()), s);
    const changed = setStatus(s, "a", status({ changed: 1 }));
    assert.notEqual(changed, s);
    assert.equal(gitStatusOf(changed, "a").changed, 1);
  });

  it("setOpenPrs distingue non disponibile (null) da non letto", () => {
    const s = setOpenPrs(INITIAL_GIT, "a", null);
    assert.equal(openPullRequestsOf(s, "a"), null);
    assert.equal(setOpenPrs(s, "a", null), s);
    assert.equal(openPullRequestsOf(setOpenPrs(s, "a", 2), "a"), 2);
    assert.equal(openPullRequestsOf(INITIAL_GIT, "a"), null);
  });

  it("retain toglie i workspace non più visibili; niente da togliere = stesso stato", () => {
    let s = setStatus(INITIAL_GIT, "a", status());
    s = setStatus(s, "b", status());
    s = setOpenPrs(s, "b", 1);
    assert.equal(retain(s, new Set(["a", "b"])), s);
    const kept = retain(s, new Set(["a"]));
    assert.deepEqual(Object.keys(kept.status), ["a"]);
    assert.deepEqual(kept.openPrs, {});
  });
});

describe("stores/git: createGitStore", () => {
  it("notifica solo quando qualcosa cambia davvero", () => {
    const store = createGitStore();
    let notified = 0;
    store.subscribe(() => notified++);
    store.setStatus("a", status());
    store.setStatus("a", status());
    store.setOpenPrs("a", 1);
    store.setOpenPrs("a", 1);
    store.retain(new Set(["a"]));
    assert.equal(notified, 2);
    store.retain(new Set());
    assert.equal(notified, 3);
    assert.deepEqual(store.getState(), INITIAL_GIT);
  });
});
