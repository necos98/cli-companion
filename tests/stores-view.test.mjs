import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { dashboardShown, overlayShown, shownView } from "../src/stores/view.ts";
import { INITIAL_LAYOUT_STATE } from "../src/stores/layout.ts";
import { INITIAL_NAV } from "../src/stores/nav.ts";

const layoutOf = (activeWorkspaceId, focusedWorkspaceId = null) => ({
  layout: { ...INITIAL_LAYOUT_STATE.layout, activeWorkspaceId },
  focusedWorkspaceId,
});
const nav = (view, section = "sessions") => ({ ...INITIAL_NAV, view, section });

describe("view: shownView", () => {
  it("Home e In attesa di te valgono sempre", () => {
    assert.equal(shownView(layoutOf("a"), nav("home")), "home");
    assert.equal(shownView(layoutOf(null), nav("inbox")), "inbox");
  });

  it("la dashboard dei terminali vale anche senza un workspace mostrato", () => {
    assert.equal(shownView(layoutOf(null), nav("terminals")), "terminals");
    assert.equal(dashboardShown(nav("terminals")), true);
    assert.equal(dashboardShown(nav("workspace")), false);
  });

  it("il workspace mostrato, anche senza gruppo (a fuoco)", () => {
    assert.equal(shownView(layoutOf("a"), nav("workspace")), "workspace");
    assert.equal(shownView(layoutOf(null, "b"), nav("workspace")), "workspace");
  });

  it("nessun workspace da mostrare: la Home", () => {
    assert.equal(shownView(layoutOf(null), nav("workspace")), "home");
  });
});

describe("view: overlayShown", () => {
  it("i terminali sono in vista solo con le Sessioni del workspace aperte", () => {
    assert.equal(overlayShown(layoutOf("a"), nav("workspace", "sessions")), false);
    for (const section of ["tasks", "code"]) {
      assert.equal(overlayShown(layoutOf("a"), nav("workspace", section)), true, section);
    }
  });

  it("Home e In attesa di te coprono i terminali", () => {
    assert.equal(overlayShown(layoutOf("a"), nav("home")), true);
    assert.equal(overlayShown(layoutOf("a"), nav("inbox")), true);
  });

  it("nella dashboard i terminali sono in vista, qualunque sezione abbia aperta il workspace", () => {
    for (const section of ["sessions", "tasks", "code"]) {
      assert.equal(overlayShown(layoutOf("a"), nav("terminals", section)), false, section);
    }
    assert.equal(overlayShown(layoutOf(null), nav("terminals")), false);
  });

  it("senza workspace mostrato non c'è nulla da mettere a fuoco", () => {
    assert.equal(overlayShown(layoutOf(null), nav("workspace")), true);
    assert.equal(overlayShown(layoutOf(null, "b"), nav("workspace")), false);
  });
});
