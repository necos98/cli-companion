import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { INITIAL_PANE_VIEWS, createPaneViewStore, forgetTab, paneViewOf, setPaneView } from "../src/stores/paneView.ts";

describe("paneView: transizioni", () => {
  it("senza voce la vista e' il terminale", () => {
    assert.equal(paneViewOf(INITIAL_PANE_VIEWS, "t"), "terminal");
  });

  it("setPaneView sceglie la chat per un tab, senza toccare gli altri", () => {
    const s = setPaneView(setPaneView(INITIAL_PANE_VIEWS, "a", "chat"), "b", "chat");
    assert.equal(paneViewOf(s, "a"), "chat");
    assert.equal(paneViewOf(s, "b"), "chat");
    assert.equal(paneViewOf(s, "c"), "terminal");
  });

  it("stessa vista = stesso stato", () => {
    const s = setPaneView(INITIAL_PANE_VIEWS, "a", "chat");
    assert.equal(setPaneView(s, "a", "chat"), s);
    assert.equal(setPaneView(INITIAL_PANE_VIEWS, "a", "terminal"), INITIAL_PANE_VIEWS);
  });

  it("tornare al terminale toglie la voce", () => {
    const s = setPaneView(INITIAL_PANE_VIEWS, "a", "chat");
    assert.deepEqual(setPaneView(s, "a", "terminal"), {});
  });

  it("forgetTab toglie la voce; tab senza voce = stesso stato", () => {
    const s = setPaneView(INITIAL_PANE_VIEWS, "a", "chat");
    assert.deepEqual(forgetTab(s, "a"), {});
    assert.equal(forgetTab(s, "zzz"), s);
    assert.equal(forgetTab(s, "toString"), s);
  });
});

describe("paneView: archivio", () => {
  it("notifica solo se cambia qualcosa", () => {
    const store = createPaneViewStore();
    let calls = 0;
    store.subscribe(() => calls++);
    store.choose("a", "chat");
    store.choose("a", "chat");
    assert.equal(calls, 1);
    store.forget("a");
    store.forget("a");
    assert.equal(calls, 2);
    assert.equal(paneViewOf(store.getState(), "a"), "terminal");
  });
});
