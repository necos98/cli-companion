import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { discoveredProjects, discoveryMessage, isSearching } from "../src/lib/newProjects.ts";

const ROOT = "C:\\Projects";
const OTHER = "D:\\Lavoro";

const project = (name, root = ROOT) => ({
  name,
  path: `${root}\\${name}`,
  git: true,
  contains_workspace: false,
  error: null,
});
const scan = (projects, error = null) => ({ projects, error });
const folders = (...list) => ({ folders: list, automatic: false });
const discovery = (over) => ({ folders: folders(ROOT), loadError: null, scans: {}, ...over });

describe("elenco dei progetti nuovi", () => {
  const names = (...list) => discoveredProjects(folders(ROOT), { [ROOT]: scan(list.map((n) => project(n))) });

  it("ordine italiano: senza maiuscole e accenti, numeri in ordine naturale", () => {
    const sorted = names("zeta", "Èlite", "sito 10", "eco", "Fari", "sito 2", "àncora", "Bar").map((p) => p.name);
    assert.deepEqual(sorted, ["àncora", "Bar", "eco", "Èlite", "Fari", "sito 2", "sito 10", "zeta"]);
  });

  it("più cartelle danno un solo elenco; a parità di nome decide il percorso", () => {
    const scans = {
      [OTHER]: scan([project("app", OTHER), project("beta", OTHER)]),
      [ROOT]: scan([project("zoo"), project("app")]),
    };
    const paths = discoveredProjects(folders(OTHER, ROOT), scans).map((p) => p.path);
    assert.deepEqual(paths, ["C:\\Projects\\app", "D:\\Lavoro\\app", "D:\\Lavoro\\beta", "C:\\Projects\\zoo"]);
  });

  it("una cartella lenta o in errore non nasconde i risultati delle altre", () => {
    const ok = scan([project("app")]);
    assert.deepEqual(discoveredProjects(folders(ROOT, OTHER), { [ROOT]: ok }), ok.projects);
    const failed = { [ROOT]: ok, [OTHER]: scan([], "la cartella non risponde") };
    assert.deepEqual(discoveredProjects(folders(ROOT, OTHER), failed), ok.projects);
  });

  it("una cartella tolta dall'elenco non conta più, e senza cartelle non c'è nulla", () => {
    const scans = { [ROOT]: scan([project("app")]) };
    assert.deepEqual(discoveredProjects(folders(OTHER), scans), []);
    assert.deepEqual(discoveredProjects(null, scans), []);
  });

  it("gli esiti ricevuti non cambiano", () => {
    const projects = Object.freeze([project("b"), project("a")]);
    discoveredProjects(folders(ROOT), { [ROOT]: scan(projects) });
    assert.deepEqual(
      projects.map((p) => p.name),
      ["b", "a"],
    );
  });
});

describe("stato della ricerca", () => {
  it("in corso finché manca una cartella", () => {
    assert.equal(isSearching(discovery({ folders: null })), true);
    const half = discovery({ folders: folders(ROOT, OTHER), scans: { [ROOT]: scan([project("a")]) } });
    assert.equal(isSearching(half), true);
    assert.equal(discoveryMessage(half, 1, 1), "Ricerca in corso…");
    assert.equal(isSearching(discovery({ scans: { [ROOT]: scan([]) } })), false);
  });

  it("le cartelle non lette fermano la ricerca", () => {
    const failed = discovery({ folders: null, loadError: "disco" });
    assert.equal(isSearching(failed), false);
    assert.equal(discoveryMessage(failed, 0, 0), "");
    assert.equal(isSearching(discovery({ loadError: "disco" })), false);
  });

  it("senza cartelle invita a sceglierne una", () => {
    const none = discovery({ folders: { folders: [], automatic: true } });
    assert.equal(isSearching(none), false);
    assert.match(discoveryMessage(none, 0, 0), /Scegli la cartella/);
  });

  it("nessun progetto nuovo si dice solo se la ricerca è completa", () => {
    assert.equal(discoveryMessage(discovery({ scans: { [ROOT]: scan([]) } }), 0, 0), "Nessun progetto nuovo.");
    const failed = discovery({ scans: { [ROOT]: scan([], "cartella non trovata") } });
    assert.match(discoveryMessage(failed, 0, 0), /non è completa/);
  });

  it("conta i progetti, anche filtrati", () => {
    const done = discovery({ scans: { [ROOT]: scan([]) } });
    assert.equal(discoveryMessage(done, 1, 1), "1 progetto");
    assert.equal(discoveryMessage(done, 19, 19), "19 progetti");
    assert.equal(discoveryMessage(done, 19, 2), "2 di 19 progetti");
    assert.match(discoveryMessage(done, 19, 0), /filtro/);
  });
});
