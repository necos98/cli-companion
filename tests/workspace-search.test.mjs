import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { matchesWords, normalizeSearch, searchWords } from "../src/lib/textSearch.ts";
import { filterWorkspaces, folderName } from "../src/lib/workspaceSearch.ts";

const ws = (id, name, path) => ({ id, name, path });

const WORKSPACES = [
  ws("a", "cli-companion", "C:\\Projects\\cli-companion"),
  ws("b", "Gestionale Expo", "C:\\Projects\\sme-gecoexpo\\"),
  ws("c", "Città dei bambini", "/home/user/citta"),
  ws("d", "lampo", "C:\\Projects\\lampo"),
];

const ids = (list) => list.map((w) => w.id);

describe("ricerca testuale", () => {
  it("normalizza maiuscole e accenti", () => {
    assert.equal(normalizeSearch("CITTÀ Perché"), "citta perche");
  });

  it("divide il testo cercato in parole, ignorando gli spazi in più", () => {
    assert.deepEqual(searchWords("  Foo   BÀR "), ["foo", "bar"]);
    assert.deepEqual(searchWords("   "), []);
  });

  it("ogni parola deve comparire, in qualsiasi ordine", () => {
    assert.equal(matchesWords("Gestionale Expo", ["expo", "gest"]), true);
    assert.equal(matchesWords("Gestionale Expo", ["expo", "fiera"]), false);
    assert.equal(matchesWords("qualsiasi", []), true);
  });
});

describe("ricerca dei workspace", () => {
  it("senza testo restituisce lo stesso elenco", () => {
    assert.equal(filterWorkspaces(WORKSPACES, ""), WORKSPACES);
    assert.equal(filterWorkspaces(WORKSPACES, "   "), WORKSPACES);
  });

  it("trova per parte del nome, senza badare a maiuscole e accenti", () => {
    assert.deepEqual(ids(filterWorkspaces(WORKSPACES, "COMP")), ["a"]);
    assert.deepEqual(ids(filterWorkspaces(WORKSPACES, "città")), ["c"]);
    assert.deepEqual(ids(filterWorkspaces(WORKSPACES, "citta bamb")), ["c"]);
  });

  it("trova per nome della cartella, anche diverso dal nome del workspace", () => {
    assert.deepEqual(ids(filterWorkspaces(WORKSPACES, "gecoexpo")), ["b"]);
  });

  it("non cerca nel resto del percorso: 'projects' non corrisponde a tutti", () => {
    assert.deepEqual(ids(filterWorkspaces(WORKSPACES, "projects")), []);
    assert.deepEqual(ids(filterWorkspaces(WORKSPACES, "home")), []);
  });

  it("mantiene l'ordine dell'utente", () => {
    assert.deepEqual(ids(filterWorkspaces(WORKSPACES, "o")), ["a", "b", "d"]);
  });

  it("nessuna corrispondenza: elenco vuoto", () => {
    assert.deepEqual(filterWorkspaces(WORKSPACES, "inesistente"), []);
    assert.deepEqual(filterWorkspaces([], "lampo"), []);
  });

  it("il nome della cartella è l'ultimo segmento, con separatori Windows o Linux", () => {
    assert.equal(folderName("C:\\Projects\\lampo"), "lampo");
    assert.equal(folderName("C:\\Projects\\lampo\\\\"), "lampo");
    assert.equal(folderName("/home/user/app/"), "app");
    assert.equal(folderName("/"), "");
    assert.equal(folderName(""), "");
  });

  it("cerca anche nel testo aggiunto, insieme a nome e cartella", () => {
    const extra = (w) => (w.id === "d" ? "@octo-cat" : "");
    assert.deepEqual(ids(filterWorkspaces(WORKSPACES, "OCTO", extra)), ["d"]);
    assert.deepEqual(ids(filterWorkspaces(WORKSPACES, "@octo lampo", extra)), ["d"]);
    assert.deepEqual(ids(filterWorkspaces(WORKSPACES, "octo expo", extra)), []);
  });
});
