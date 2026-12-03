import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { buildRows } from "../src/lib/fileTree.ts";
import { navigableRows, treeKeyAction } from "../src/lib/fileTreeNav.ts";

const file = (name) => ({ name, kind: "file", size: 1, ignored: false });
const dir = (name) => ({ name, kind: "dir", size: 0, ignored: false });
const ready = (entries) => ({ status: "ready", entries, truncated: false });

const loaded = new Map(
  Object.entries({
    "": ready([dir("src"), dir("empty"), file("a.txt")]),
    src: ready([file("main.rs"), file("lib.rs")]),
    empty: ready([]),
  }),
);
// src (aperta), src/main.rs, src/lib.rs, empty (aperta, vuota: ha un avviso), a.txt
const rows = buildRows(loaded, new Set(["src", "empty"]), "");
const collapsed = buildRows(loaded, new Set(), "");
const act = (r, active, key, page = 5) => treeKeyAction(r, active, key, page);

describe("fileTreeNav: movimento", () => {
  it("salta le righe di servizio", () => {
    assert.deepEqual(
      navigableRows(rows).map((r) => r.path),
      ["src", "src/main.rs", "src/lib.rs", "empty", "a.txt"],
    );
    assert.deepEqual(act(rows, "empty", "ArrowDown"), { type: "move", path: "a.txt" });
  });

  it("Su e Giu' si fermano ai bordi", () => {
    assert.deepEqual(act(rows, "src", "ArrowUp"), { type: "move", path: "src" });
    assert.deepEqual(act(rows, "a.txt", "ArrowDown"), { type: "move", path: "a.txt" });
  });

  it("senza riga attiva si parte dalla prima", () => {
    assert.deepEqual(act(rows, null, "ArrowDown"), { type: "move", path: "src/main.rs" });
  });

  it("Home, Fine e i salti di pagina", () => {
    assert.deepEqual(act(rows, "src/lib.rs", "Home"), { type: "move", path: "src" });
    assert.deepEqual(act(rows, "src/lib.rs", "End"), { type: "move", path: "a.txt" });
    assert.deepEqual(act(rows, "src", "PageDown", 2), { type: "move", path: "src/lib.rs" });
  });

  it("altri tasti e liste vuote non fanno nulla", () => {
    assert.equal(act(rows, "src", "x"), null);
    assert.equal(act([], null, "ArrowDown"), null);
  });
});

describe("fileTreeNav: apri e chiudi", () => {
  it("Destra apre una cartella chiusa", () => {
    assert.deepEqual(act(collapsed, "src", "ArrowRight"), { type: "expand", path: "src" });
  });

  it("Destra su una cartella aperta va al primo figlio", () => {
    assert.deepEqual(act(rows, "src", "ArrowRight"), { type: "move", path: "src/main.rs" });
  });

  it("Destra su una cartella aperta e vuota, o su un file, non fa nulla", () => {
    assert.equal(act(rows, "empty", "ArrowRight"), null);
    assert.equal(act(rows, "a.txt", "ArrowRight"), null);
  });

  it("Sinistra chiude una cartella aperta, altrimenti sale al genitore", () => {
    assert.deepEqual(act(rows, "src", "ArrowLeft"), { type: "collapse", path: "src" });
    assert.deepEqual(act(rows, "src/lib.rs", "ArrowLeft"), { type: "move", path: "src" });
    assert.equal(act(collapsed, "src", "ArrowLeft"), null);
    assert.equal(act(rows, "a.txt", "ArrowLeft"), null);
  });

  it("Invio e Spazio aprono un file e alternano una cartella", () => {
    for (const key of ["Enter", " "]) {
      assert.deepEqual(act(rows, "a.txt", key), { type: "open", path: "a.txt" });
      assert.deepEqual(act(rows, "src", key), { type: "collapse", path: "src" });
      assert.deepEqual(act(collapsed, "src", key), { type: "expand", path: "src" });
    }
  });
});
