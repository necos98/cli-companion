import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { ancestorDirs, buildRows, joinRelPath, nameMatches, parentDir, ROOT_DIR } from "../src/lib/fileTree.ts";

const file = (name, extra = {}) => ({ name, kind: "file", size: 1, ignored: false, ...extra });
const dir = (name, extra = {}) => ({ name, kind: "dir", size: 0, ignored: false, ...extra });
const ready = (entries, truncated = false) => ({ status: "ready", entries, truncated });
const dirs = (obj) => new Map(Object.entries(obj));
const paths = (rows) => rows.map((r) => (r.kind === "entry" ? r.path : `~${r.notice}`));

describe("fileTree: percorsi", () => {
  it("unisce e separa i percorsi relativi", () => {
    assert.equal(joinRelPath(ROOT_DIR, "a"), "a");
    assert.equal(joinRelPath("a/b", "c.rs"), "a/b/c.rs");
    assert.equal(parentDir("a/b/c.rs"), "a/b");
    assert.equal(parentDir("a"), ROOT_DIR);
  });

  it("elenca gli antenati dalla cartella piu' vicina", () => {
    assert.deepEqual(ancestorDirs("a/b/c.rs"), ["a/b", "a"]);
    assert.deepEqual(ancestorDirs("a"), []);
  });
});

describe("fileTree: buildRows", () => {
  const loaded = dirs({
    "": ready([dir("src"), dir("docs"), file("README.md")]),
    src: ready([dir("pty"), file("main.rs")]),
    "src/pty": ready([file("mod.rs")]),
  });

  it("senza radice letta non ci sono righe", () => {
    assert.deepEqual(buildRows(dirs({}), new Set(), ""), []);
    assert.deepEqual(buildRows(dirs({ "": { status: "loading" } }), new Set(), ""), []);
  });

  it("mostra la radice con le cartelle chiuse, nell'ordine del backend", () => {
    const rows = buildRows(loaded, new Set(), "");
    assert.deepEqual(paths(rows), ["src", "docs", "README.md"]);
    assert.ok(rows.every((r) => r.depth === 0 && r.parent === null));
    assert.equal(rows[0].expanded, false);
  });

  it("apre le cartelle con profondita' e genitore", () => {
    const rows = buildRows(loaded, new Set(["src", "src/pty"]), "");
    assert.deepEqual(paths(rows), ["src", "src/pty", "src/pty/mod.rs", "src/main.rs", "docs", "README.md"]);
    const mod = rows.find((r) => r.path === "src/pty/mod.rs");
    assert.equal(mod.depth, 2);
    assert.equal(mod.parent, "src/pty");
    assert.equal(rows[0].expanded, true);
  });

  it("una cartella aperta e non ancora letta mostra il caricamento", () => {
    const rows = buildRows(loaded, new Set(["docs"]), "");
    assert.deepEqual(paths(rows), ["src", "docs", "~loading", "README.md"]);
    assert.equal(rows[2].depth, 1);
  });

  it("una cartella che non si e' potuta leggere mostra l'errore, una vuota lo dice", () => {
    const state = dirs({
      "": ready([dir("a"), dir("b")]),
      a: { status: "error", message: "boom" },
      b: ready([]),
    });
    assert.deepEqual(paths(buildRows(state, new Set(["a", "b"]), "")), ["a", "~error", "b", "~empty"]);
  });

  it("segnala un elenco troncato, nella radice e in una cartella", () => {
    const state = dirs({ "": ready([dir("a")], true), a: ready([file("x")], true) });
    assert.deepEqual(paths(buildRows(state, new Set(["a"]), "")), ["a", "a/x", "~truncated", "~truncated"]);
  });

  it("le chiavi degli avvisi sono distinte per cartella", () => {
    const state = dirs({ "": ready([dir("a")], true), a: ready([], true) });
    const keys = buildRows(state, new Set(["a"]), "")
      .filter((r) => r.kind === "notice")
      .map((r) => r.key);
    assert.equal(new Set(keys).size, keys.length);
  });
});

describe("fileTree: filtro", () => {
  const loaded = dirs({
    "": ready([dir("src"), dir("docs"), file("Readme.md")]),
    src: ready([dir("pty"), file("main.rs")]),
    "src/pty": ready([file("mod.rs"), file("spawn.rs")]),
  });

  it("confronta senza distinguere le maiuscole e ignora gli spazi ai bordi", () => {
    assert.equal(nameMatches("README.md", " readme "), true);
    assert.equal(nameMatches("a", ""), true);
    assert.equal(nameMatches("a", "b"), false);
  });

  it("tiene gli antenati dei file trovati, aperti anche se erano chiusi", () => {
    const rows = buildRows(loaded, new Set(), "SPAWN");
    assert.deepEqual(paths(rows), ["src", "src/pty", "src/pty/spawn.rs"]);
    assert.ok(rows[0].expanded && rows[1].expanded);
  });

  it("una cartella che corrisponde per nome resta, chiusa; senza avvisi di servizio", () => {
    const rows = buildRows(loaded, new Set(), "docs");
    assert.deepEqual(paths(rows), ["docs"]);
    assert.equal(rows[0].expanded, false);
  });

  it("guarda solo gli elementi caricati", () => {
    const partial = dirs({ "": ready([dir("src")]) });
    assert.deepEqual(paths(buildRows(partial, new Set(), "main")), []);
  });

  it("senza corrispondenze non c'e' nessuna riga", () => {
    assert.deepEqual(buildRows(loaded, new Set(), "zzz"), []);
  });
});
