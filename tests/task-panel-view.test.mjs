import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  PANEL_WIDTH_CSS,
  TASK_PANEL_VIEW_STORAGE_KEY,
  TASK_TAB_ID,
  activeTabId,
  nextTabIndex,
  otherWidthMode,
  readPanelView,
  widthModeOf,
  withActiveTab,
  withWidthMode,
  writePanelView,
} from "../src/lib/taskPanelView.ts";

const memory = (initial) => {
  const data = new Map(initial === undefined ? [] : [[TASK_PANEL_VIEW_STORAGE_KEY, initial]]);
  return { getItem: (k) => data.get(k) ?? null, setItem: (k, v) => void data.set(k, v), data };
};

describe("pannello Task: vista (tab e larghezza)", () => {
  it("storage assente, vuoto o rotto = tutto di default", () => {
    assert.deepEqual(readPanelView(null), {});
    assert.deepEqual(readPanelView(memory()), {});
    assert.deepEqual(readPanelView(memory("{non json")), {});
    assert.deepEqual(readPanelView(memory("[1]")), {});
    assert.deepEqual(readPanelView(memory('"x"')), {});
  });

  it("scarta i valori non validi e tiene gli altri", () => {
    const raw = JSON.stringify({
      a: { tab: "git", widths: { git: "wide", file: "enorme", task: 3 } },
      b: { tab: 5, widths: "wide" },
      c: "x",
      d: { tab: "" },
    });
    assert.deepEqual(readPanelView(memory(raw)), { a: { tab: "git", widths: { git: "wide" } } });
  });

  it("una chiave __proto__ non inquina la mappa", () => {
    const raw = '{"__proto__":{"tab":"git"},"w":{"tab":"file"}}';
    const map = readPanelView(memory(raw));
    assert.equal(Object.getPrototypeOf(map), Object.prototype);
    assert.equal({}.tab, undefined);
    assert.equal(map.w.tab, "file");
  });

  it("accessor che lancia: nessun errore", () => {
    const boom = {
      getItem() {
        throw new Error("blocked");
      },
      setItem() {
        throw new Error("quota");
      },
    };
    assert.deepEqual(readPanelView(boom), {});
    assert.doesNotThrow(() => writePanelView(boom, { a: { tab: "git" } }));
  });

  it("scrittura e rilettura", () => {
    const storage = memory();
    const map = withWidthMode(withActiveTab({}, "ws", "git"), "ws", "git", "wide");
    writePanelView(storage, map);
    assert.deepEqual(readPanelView(storage), { ws: { tab: "git", widths: { git: "wide" } } });
  });

  it("la tab attiva e' per workspace; una tab tolta torna a Task", () => {
    const map = withActiveTab({}, "ws1", "git");
    assert.equal(activeTabId(map, "ws1", [TASK_TAB_ID, "git"]), "git");
    assert.equal(activeTabId(map, "ws2", [TASK_TAB_ID, "git"]), TASK_TAB_ID);
    assert.equal(activeTabId(map, "ws1", [TASK_TAB_ID]), TASK_TAB_ID);
  });

  it("la larghezza e' per (workspace, tab) e cambiarne una non tocca le altre", () => {
    let map = withWidthMode({}, "ws1", "git", "wide");
    map = withWidthMode(map, "ws1", "file", "narrow");
    assert.equal(widthModeOf(map, "ws1", "git"), "wide");
    assert.equal(widthModeOf(map, "ws1", "file", "wide"), "narrow");
    assert.equal(widthModeOf(map, "ws1", TASK_TAB_ID), "narrow");
    assert.equal(widthModeOf(map, "ws2", "git"), "narrow");
    assert.equal(widthModeOf(map, "ws2", "git", "wide"), "wide");
  });

  it("cambiare la tab non cancella le larghezze", () => {
    const map = withActiveTab(withWidthMode({}, "ws", "git", "wide"), "ws", "file");
    assert.equal(widthModeOf(map, "ws", "git"), "wide");
  });

  it("le funzioni non mutano la mappa di partenza", () => {
    const map = withActiveTab({}, "ws", "git");
    const snapshot = JSON.stringify(map);
    withWidthMode(map, "ws", "git", "wide");
    withActiveTab(map, "ws", "file");
    assert.equal(JSON.stringify(map), snapshot);
  });

  it("otherWidthMode e larghezze CSS", () => {
    assert.equal(otherWidthMode("narrow"), "wide");
    assert.equal(otherWidthMode("wide"), "narrow");
    assert.notEqual(PANEL_WIDTH_CSS.narrow, PANEL_WIDTH_CSS.wide);
  });
});

describe("nextTabIndex", () => {
  it("frecce circolari, Home e End", () => {
    assert.equal(nextTabIndex(3, 0, "ArrowRight"), 1);
    assert.equal(nextTabIndex(3, 2, "ArrowRight"), 0);
    assert.equal(nextTabIndex(3, 0, "ArrowLeft"), 2);
    assert.equal(nextTabIndex(3, 1, "ArrowLeft"), 0);
    assert.equal(nextTabIndex(3, 1, "Home"), 0);
    assert.equal(nextTabIndex(3, 0, "End"), 2);
  });
  it("altri tasti e nessuna tab: null", () => {
    assert.equal(nextTabIndex(3, 0, "ArrowDown"), null);
    assert.equal(nextTabIndex(3, 0, "a"), null);
    assert.equal(nextTabIndex(0, 0, "ArrowRight"), null);
  });
  it("una tab sola resta ferma", () => {
    assert.equal(nextTabIndex(1, 0, "ArrowRight"), 0);
    assert.equal(nextTabIndex(1, 0, "ArrowLeft"), 0);
  });
});
