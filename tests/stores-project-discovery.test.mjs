import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { INITIAL_PROJECT_DISCOVERY, createProjectDiscoveryStore } from "../src/stores/projectDiscovery.ts";

const ROOT = "C:\\Projects";
const FOLDERS = { folders: [ROOT], automatic: true };
const EMPTY = { projects: [], error: null };

describe("archivio della ricerca dei progetti", () => {
  it("all'inizio non ci sono cartelle, errori né esiti", () => {
    assert.deepEqual(INITIAL_PROJECT_DISCOVERY, { folders: null, loadError: null, run: 0, scans: {} });
  });

  it("una nuova ricerca toglie gli esiti e l'errore precedenti, non le cartelle", () => {
    const store = createProjectDiscoveryStore();
    const first = store.started();
    store.foldersLoaded(FOLDERS);
    store.scanned(first, ROOT, EMPTY);
    store.foldersFailed("disco");
    const second = store.started();
    assert.notEqual(second, first);
    assert.deepEqual(store.getState(), { folders: FOLDERS, loadError: null, run: second, scans: {} });
  });

  it("l'esito in ritardo di una ricerca precedente si scarta", () => {
    const store = createProjectDiscoveryStore();
    const old = store.started();
    const current = store.started();
    store.scanned(old, ROOT, { projects: [], error: "vecchio" });
    assert.deepEqual(store.getState().scans, {});
    store.scanned(current, ROOT, EMPTY);
    assert.deepEqual(store.getState().scans, { [ROOT]: EMPTY });
  });

  it("una lettura fallita tiene le cartelle note, una riuscita toglie l'errore", () => {
    const store = createProjectDiscoveryStore();
    store.foldersLoaded(FOLDERS);
    store.foldersFailed("disco");
    assert.deepEqual([store.getState().folders, store.getState().loadError], [FOLDERS, "disco"]);
    store.foldersLoaded({ folders: [], automatic: true });
    assert.equal(store.getState().loadError, null);
  });
});
