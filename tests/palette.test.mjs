import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { PALETTE_MAX, archivedEntries, filterPalette, movePaletteIndex } from "../src/lib/palette.ts";
import { workspaceFolderPath } from "../src/lib/platform.ts";

const entry = (id, group, label, extra = {}) => ({ id, group, label, ...extra });

const ENTRIES = [
  entry("t1", "Task", "#12 Barra di stato", { hint: "cli-companion" }),
  entry("s1", "Sessioni", "claude", { hint: "lampo" }),
  entry("g1", "Vai a", "In attesa di te"),
  entry("a1", "Azioni", "Nuova sessione in lampo"),
  entry("a2", "Azioni", "Impostazioni dell'app"),
  entry("g2", "Vai a", "cli-companion", { hint: "workspace" }),
];

describe("palette: filtro", () => {
  it("senza testo: tutto tranne i task, per gruppo (Azioni, Vai a, Sessioni)", () => {
    assert.deepEqual(
      filterPalette(ENTRIES, "  ").map((e) => e.id),
      ["a1", "a2", "g1", "g2", "s1"],
    );
  });

  it("i task compaiono cercando per numero o titolo", () => {
    assert.deepEqual(
      filterPalette(ENTRIES, "#12").map((e) => e.id),
      ["t1"],
    );
    assert.deepEqual(
      filterPalette(ENTRIES, "barra").map((e) => e.id),
      ["t1"],
    );
  });

  it("ogni parola deve comparire, anche nel suggerimento; maiuscole e accenti non contano", () => {
    assert.deepEqual(
      filterPalette(ENTRIES, "LAMPO sessione").map((e) => e.id),
      ["a1"],
    );
    assert.deepEqual(
      filterPalette(ENTRIES, "cli").map((e) => e.id),
      ["g2", "t1"],
    );
    assert.deepEqual(
      filterPalette([entry("x", "Azioni", "Apri la città")], "citta").map((e) => e.id),
      ["x"],
    );
    assert.deepEqual(filterPalette(ENTRIES, "nessuna corrispondenza"), []);
  });

  it("al massimo PALETTE_MAX voci", () => {
    const many = Array.from({ length: PALETTE_MAX + 10 }, (_, i) => entry(`s${i}`, "Sessioni", `sessione ${i}`));
    assert.equal(filterPalette(many, "").length, PALETTE_MAX);
  });
});

describe("palette: workspace archiviati", () => {
  it("una sola voce, trovabile, solo se c'è almeno un archiviato", () => {
    assert.deepEqual(archivedEntries([]), []);
    assert.deepEqual(archivedEntries([{ archived: false }]), []);
    const entries = archivedEntries([{ archived: true }, { archived: false }, { archived: true }]);
    assert.deepEqual(
      entries.map((e) => e.label),
      ["Ripristina un workspace archiviato"],
    );
    for (const query of ["ripristina", "archiviati", "riattiva workspace"]) {
      assert.deepEqual(filterPalette([...ENTRIES, ...entries], query), entries, query);
    }
  });
});

describe("palette: frecce", () => {
  it("scendono e salgono girando in tondo", () => {
    assert.equal(movePaletteIndex(0, 1, 3), 1);
    assert.equal(movePaletteIndex(2, 1, 3), 0);
    assert.equal(movePaletteIndex(0, -1, 3), 2);
    assert.equal(movePaletteIndex(5, 1, 0), 0);
  });
});

describe("platform: percorso della cartella del workspace", () => {
  it("locale: il percorso com'è", () => {
    assert.equal(workspaceFolderPath({ kind: "windows", path: "C:\\Projects\\x" }), "C:\\Projects\\x");
    assert.equal(workspaceFolderPath({ kind: "windows", path: "/home/me/x" }), "/home/me/x");
  });

  it("WSL: percorso UNC della distro, come wsl_unc_path nel backend", () => {
    assert.equal(
      workspaceFolderPath({ kind: "wsl", distro: "Ubuntu", path: "/home/me/proj/" }),
      "\\\\wsl.localhost\\Ubuntu\\home\\me\\proj",
    );
    assert.equal(workspaceFolderPath({ kind: "wsl", distro: "Ubuntu", path: "/" }), "\\\\wsl.localhost\\Ubuntu");
    assert.equal(workspaceFolderPath({ kind: "wsl", distro: null, path: "/home/me" }), "/home/me");
  });
});
