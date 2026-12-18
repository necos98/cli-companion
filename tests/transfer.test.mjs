import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  cloneable,
  clonesToStart,
  importRequest,
  mappedRoot,
  newDraft,
  rowChoice,
  rowChoices,
  summaryLines,
  withAllClones,
  withMapping,
  withPlace,
  withRowChoice,
} from "../src/lib/transfer.ts";
import { createTransferStore, nextClone } from "../src/stores/transfer.ts";

const local = (path) => ({ kind: "windows", path });
const planned = (id, outcome) => ({ id, name: id, outcome, repositories: [], manual: [] });

describe("transfer: scelte sull'import", () => {
  it("una radice si cambia, si ricambia e si ripristina", () => {
    const from = local("C:\\Projects");
    const moved = withMapping(newDraft(false), from, local("D:\\Lavoro"));
    const again = withMapping(moved, from, local("E:\\x"));
    assert.deepEqual(mappedRoot(again, from), local("E:\\x"));
    assert.equal(again.mappings.length, 1);
    assert.deepEqual(withMapping(again, from, null).mappings, []);
    assert.deepEqual(withMapping(again, from, local("C:\\Projects")).mappings, []);
  });

  it("la distro distingue due cartelle con lo stesso percorso", () => {
    const wsl = (distro) => ({ kind: "wsl", path: "/home/u", distro });
    const draft = withMapping(newDraft(false), wsl("Ubuntu"), wsl("Debian"));
    assert.equal(mappedRoot(draft, wsl("Fedora")), null);
    assert.deepEqual(mappedRoot(draft, wsl("Ubuntu")), wsl("Debian"));
  });

  it("la prima scelta è quella proposta, e clonare va chiesto", () => {
    for (const outcome of ["found", "clone", "choose", "existing"]) {
      assert.equal(rowChoice(newDraft(false), planned("a", outcome)), rowChoices(outcome)[0]);
    }
    assert.equal(rowChoice(newDraft(false), planned("a", "clone")), "later");
    assert.equal(rowChoice(newDraft(true), planned("a", "existing")), "keep");
  });

  it("una scelta che non vale più per il nuovo esito torna quella proposta", () => {
    const draft = withRowChoice(newDraft(false), "a", "clone");
    assert.equal(rowChoice(draft, planned("a", "clone")), "clone");
    assert.equal(rowChoice(draft, planned("a", "found")), "import");
    assert.equal(rowChoice(withRowChoice(draft, "a", "update"), planned("a", "found")), "import");
    assert.equal(rowChoice(withRowChoice(draft, "a", "skip"), planned("a", "choose")), "skip");
  });

  it("clonare tutti non tocca quelli saltati", () => {
    const plan = [planned("a", "clone"), planned("b", "clone"), planned("c", "found")];
    const draft = withAllClones(withRowChoice(newDraft(false), "b", "skip"), plan, true);
    assert.deepEqual(cloneable(draft, plan), ["a"]);
    assert.deepEqual(draft.clones, ["a"]);
    assert.deepEqual(withAllClones(draft, plan, false).clones, []);
  });

  it("la richiesta contiene solo ciò che si è scelto", () => {
    let draft = withPlace(newDraft(true), "a", local("E:\\a"));
    draft = withRowChoice(withRowChoice(draft, "b", "skip"), "c", "clone");
    assert.deepEqual(importRequest(draft), {
      replace: true,
      mappings: [],
      workspaces: [
        { id: "a", place: local("E:\\a"), action: null },
        { id: "b", place: null, action: "skip" },
      ],
    });
    assert.deepEqual(importRequest(withPlace(newDraft(false), "a", null)).workspaces, []);
  });

  it("si clonano solo i workspace scelti, con l'id che hanno qui", () => {
    const plan = [planned("a", "clone"), planned("b", "clone"), planned("c", "found")];
    const draft = withRowChoice(withRowChoice(newDraft(false), "a", "clone"), "c", "clone");
    const pending = [
      { id: "ws-1", exported_id: "a" },
      { id: "ws-2", exported_id: "b" },
    ];
    assert.deepEqual(clonesToStart(draft, plan, { pending }), ["ws-1"]);
  });

  it("il riepilogo salta i conteggi a zero", () => {
    const empty = { added: 0, updated: 0, kept: 0, skipped: 0, skills: 0, pending: [] };
    assert.deepEqual(summaryLines(empty), []);
    assert.deepEqual(summaryLines({ ...empty, added: 1, skills: 2 }), ["1 workspace aggiunto", "2 skill importate"]);
  });
});

describe("transfer: store", () => {
  const opened = () => {
    const store = createTransferStore();
    store.importOpened({ id: "1", replace: true });
    return store;
  };

  it("il piano di scelte superate si scarta", () => {
    const store = opened();
    const { draft } = store.getState().opened;
    assert.equal(draft.replace, true);
    store.draftChanged((d) => ({ ...d, replace: false }));
    store.planned(draft, [planned("a", "found")]);
    store.planFailed(draft, "vecchio");
    assert.deepEqual([store.getState().opened.plan, store.getState().opened.planning], [null, true]);
    store.planned(store.getState().opened.draft, [planned("a", "found")]);
    assert.equal(store.getState().opened.planning, false);
    assert.equal(store.getState().opened.plan.length, 1);
  });

  it("un errore nelle scelte resta finché non valgono", () => {
    const store = opened();
    store.planFailed(store.getState().opened.draft, "cartella non valida");
    assert.equal(store.getState().opened.planError, "cartella non valida");
    store.planned(store.getState().opened.draft, []);
    assert.equal(store.getState().opened.planError, null);
  });

  it("esportare e importare si danno il cambio nella pagina", () => {
    const store = opened();
    store.exportPrepared({ id: "2" });
    assert.equal(store.getState().opened, null);
    store.exportSaved("C:\\x.json");
    assert.deepEqual([store.getState().exported, store.getState().savedPath], [null, "C:\\x.json"]);
    store.importOpened({ id: "3", replace: false });
    store.imported({ added: 1 });
    assert.deepEqual([store.getState().opened, store.getState().summary], [null, { added: 1 }]);
    store.closed();
    assert.equal(store.getState().summary, null);
  });

  it("i cloni vanno uno alla volta, nell'ordine chiesto, e uno fallito non ferma gli altri", () => {
    const store = createTransferStore();
    store.cloneChanged("a", { phase: "queued" });
    store.cloneChanged("b", { phase: "queued" });
    assert.equal(nextClone(store.getState()), "a");
    store.cloneChanged("a", { phase: "running", progress: null });
    assert.equal(nextClone(store.getState()), null);
    store.cloneAdvanced("a", { current: 1, total: 2 });
    assert.deepEqual(store.getState().clones.a.progress, { current: 1, total: 2 });
    store.cloneChanged("a", { phase: "failed", error: "rete" });
    store.cloneAdvanced("a", { current: 2, total: 2 });
    assert.equal(store.getState().clones.a.phase, "failed");
    assert.equal(nextClone(store.getState()), "b");
    store.cloneChanged("b", null);
    assert.equal(nextClone(store.getState()), null);
  });
});
